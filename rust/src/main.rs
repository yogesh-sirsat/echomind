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
        Some(echomind::Command::Transcript(args)) => run_transcript(*args),
        Some(command) => {
            eprintln!("Command {command:?} is not implemented in the Rust migration yet.");
            ExitCode::from(2)
        }
    }
}

fn run_transcript(args: echomind::TranscriptArgs) -> ExitCode {
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let Some(audio_arg) = args.file.or(args.audio_file) else {
            return Err("Rust transcription currently requires an existing audio file".into());
        };
        if !args.plain && args.out.is_none() {
            return Err(
                "interactive transcript review is not implemented yet; use --plain or --out".into(),
            );
        }
        let mut config = echomind::config::load_config(&echomind::config::config_file()?)?;
        if let Some(provider) = args.provider {
            config.ai_provider = provider.clone();
            if args.model.is_none() {
                config.ai_model = echomind::config::default_model_for_provider(&provider).into();
            }
        }
        if let Some(model) = args.model {
            config.ai_model = model;
        }

        let audio_path = std::path::PathBuf::from(echomind::config::expand_path(&audio_arg));
        let options = echomind::transcribe::TranscriptionOptions {
            mode: args.mode.or(config.transcription_mode.clone()),
            diarize: args.diarize || config.speaker_diarization,
            timestamps: args.timestamps || config.include_timestamps,
            translate_to: args.translate.or(config.translate_to.clone()),
            custom_vocabulary: args
                .vocab
                .as_deref()
                .or(config.custom_vocabulary.as_deref())
                .map(echomind::config::parse_vocabulary)
                .unwrap_or_default(),
            prompt: args.prompt,
        };
        if options.mode.as_deref().is_some_and(|mode| {
            !mode.eq_ignore_ascii_case("smart") && !mode.eq_ignore_ascii_case("verbatim")
        }) {
            return Err("transcription mode must be either 'smart' or 'verbatim'".into());
        }
        let batch_minutes = args.batch_minutes.or(config.batch_minutes).unwrap_or(10);
        let transcript = echomind::transcribe::transcribe_file_with_options(
            &config,
            &audio_path,
            &options,
            batch_minutes,
        )?;

        if let Some(output_arg) = args.out {
            let output = std::path::PathBuf::from(echomind::config::expand_path(&output_arg));
            if let Some(parent) = output
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
            {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&output, format!("{}\n", transcript.trim()))?;
            echomind::config::add_to_history(
                &echomind::config::history_file()?,
                echomind::config::HistoryEntry {
                    timestamp: echomind::record::rfc3339_now(),
                    file_name: output
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    file_path: output.to_string_lossy().into_owned(),
                    format: output
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .unwrap_or("txt")
                        .to_owned(),
                    r#type: Some("transcript".into()),
                    transcript_path: Some(output.to_string_lossy().into_owned()),
                },
            )?;
            if !args.plain {
                println!("Transcript saved to {}", output.display());
            }
        }
        if args.plain {
            println!("{transcript}");
        }
        Ok(())
    })();
    report_result(result)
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
