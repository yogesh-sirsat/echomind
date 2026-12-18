use clap::Parser;
use std::process::ExitCode;

fn main() -> ExitCode {
    let cli = echomind::Cli::parse();
    match cli.command {
        None => {
            println!("EchoMind Rust {} — migration scaffold", echomind::VERSION);
            ExitCode::SUCCESS
        }
        Some(echomind::Command::Record) => report_result(echomind::record::run()),
        Some(echomind::Command::Config) => run_config(),
        Some(echomind::Command::History) => run_history(),
        Some(command) => {
            eprintln!("Command {command:?} is not implemented in the Rust migration yet.");
            ExitCode::from(2)
        }
    }
}

fn run_config() -> ExitCode {
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let path = echomind::config::config_file()?;
        let config = echomind::config::load_config(&path)?;
        println!("EchoMind configuration ({})", path.display());
        println!("Default format:       {}", config.default_format);
        println!("Default directory:    {}", config.default_directory);
        println!("Default quality:      {}", config.default_quality);
        println!("Waveform orientation: {}", config.waveform_orientation);
        println!("AI provider:          {}", config.ai_provider);
        println!("AI model:             {}", config.ai_model);
        println!(
            "API key configured:   {}",
            if config.api_key.as_deref().is_some_and(|key| !key.is_empty()) {
                "yes"
            } else {
                "no"
            }
        );
        println!(
            "Transcription mode:   {}",
            config.transcription_mode.as_deref().unwrap_or("smart")
        );
        println!("Speaker diarization:  {}", config.speaker_diarization);
        println!("Include timestamps:   {}", config.include_timestamps);
        println!(
            "Translate to:         {}",
            config.translate_to.as_deref().unwrap_or("(disabled)")
        );
        println!(
            "Custom vocabulary:    {}",
            config.custom_vocabulary.as_deref().unwrap_or("(empty)")
        );
        println!(
            "Batch minutes:        {}",
            config.batch_minutes.unwrap_or(10)
        );
        Ok(())
    })();
    report_result(result)
}

fn run_history() -> ExitCode {
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let path = echomind::config::history_file()?;
        let entries = echomind::config::load_history(&path)?;
        if entries.is_empty() {
            println!("No recordings found in history.");
            return Ok(());
        }
        for entry in entries {
            let kind = entry.r#type.as_deref().unwrap_or("audio");
            println!(
                "{}  [{}]  {}  {}",
                entry.timestamp, kind, entry.file_name, entry.file_path
            );
            if let Some(transcript) = entry.transcript_path {
                println!("    transcript: {transcript}");
            }
        }
        Ok(())
    })();
    report_result(result)
}

fn report_result(result: Result<(), Box<dyn std::error::Error>>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}
