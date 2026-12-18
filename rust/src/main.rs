use clap::Parser;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use std::process::{Command as ProcessCommand, ExitCode};
use std::time::Duration;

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
        Some(echomind::Command::Install) => run_install(),
        Some(echomind::Command::Transcript(args)) => run_transcript(*args),
    }
}

fn run_transcript(args: echomind::TranscriptArgs) -> ExitCode {
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let Some(audio_arg) = args.file.or(args.audio_file) else {
            return Err("Rust transcription currently requires an existing audio file".into());
        };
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

        let has_output = args.out.is_some();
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
        } else if !has_output {
            if let Some(output) = echomind::record::review_transcript_and_save(
                &config,
                &transcript,
                Some(&audio_path),
            )? {
                println!("Transcript saved to {}", output.display());
            }
        }
        Ok(())
    })();
    report_result(result)
}

fn run_config() -> ExitCode {
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let path = echomind::config::config_file()?;
        let config = echomind::config::load_config(&path)?;
        if run_config_editor(&path, config)? {
            println!("Configuration saved to {}", path.display());
        }
        Ok(())
    })();
    report_result(result)
}

fn run_config_editor(
    path: &std::path::Path,
    mut config: echomind::config::Config,
) -> Result<bool, Box<dyn std::error::Error>> {
    let mut terminal = ratatui::init();
    let result = (|| -> Result<bool, Box<dyn std::error::Error>> {
        let mut selected = 0_usize;
        let mut changed = false;
        loop {
            let status = if changed {
                "Unsaved changes"
            } else {
                "No unsaved changes"
            };
            terminal.draw(|frame| {
                echomind::ui::render_config_editor(frame, &config, selected, status)
            })?;
            if !event::poll(Duration::from_millis(100))? {
                continue;
            }
            let Event::Key(key) = event::read()? else {
                continue;
            };
            if key.kind != KeyEventKind::Press {
                continue;
            }
            match key.code {
                KeyCode::Up | KeyCode::Char('k') => selected = selected.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => selected = (selected + 1).min(14),
                KeyCode::Left | KeyCode::Right | KeyCode::Enter => {
                    if !matches!(selected, 0 | 5 | 6 | 7 | 12 | 13) {
                        change_config_value(&mut config, selected, key.code != KeyCode::Left);
                        changed = true;
                    }
                }
                KeyCode::Char(character) if matches!(selected, 0 | 5 | 6 | 7 | 12 | 13) => {
                    edit_config_text(&mut config, selected, Some(character));
                    changed = true;
                }
                KeyCode::Backspace if matches!(selected, 0 | 5 | 6 | 7 | 12 | 13) => {
                    edit_config_text(&mut config, selected, None);
                    changed = true;
                }
                KeyCode::Delete if matches!(selected, 0 | 5 | 6 | 7 | 12 | 13) => {
                    clear_config_text(&mut config, selected);
                    changed = true;
                }
                KeyCode::Char('s') => {
                    echomind::config::save_config(path, config)?;
                    return Ok(true);
                }
                KeyCode::Char('q') | KeyCode::Esc => return Ok(false),
                _ => {}
            }
        }
    })();
    ratatui::restore();
    result
}

fn change_config_value(config: &mut echomind::config::Config, selected: usize, forward: bool) {
    match selected {
        1 => cycle_string(&mut config.default_format, &["wav", "mp3", "flac"], forward),
        2 => cycle_string(
            &mut config.default_quality,
            &["low", "medium", "high"],
            forward,
        ),
        3 => cycle_string(
            &mut config.waveform_orientation,
            &["horizontal", "vertical"],
            forward,
        ),
        4 => {
            let providers = ["gemini", "openai", "groq"];
            let index = providers
                .iter()
                .position(|provider| *provider == config.ai_provider)
                .unwrap_or(0);
            let next = if forward {
                (index + 1) % providers.len()
            } else {
                (index + providers.len() - 1) % providers.len()
            };
            config.ai_provider = providers[next].to_owned();
            config.ai_model =
                echomind::config::default_model_for_provider(&config.ai_provider).into();
        }
        8 => config.live_transcription_enabled = !config.live_transcription_enabled,
        9 => {
            let verbatim = config.transcription_mode.as_deref() == Some("verbatim");
            config.transcription_mode = Some(if verbatim { "smart" } else { "verbatim" }.into());
        }
        10 => config.speaker_diarization = !config.speaker_diarization,
        11 => config.include_timestamps = !config.include_timestamps,
        14 => {
            let batches = [5, 10, 15];
            let index = batches
                .iter()
                .position(|minutes| Some(*minutes) == config.batch_minutes)
                .unwrap_or(1);
            let next = if forward {
                (index + 1) % batches.len()
            } else {
                (index + batches.len() - 1) % batches.len()
            };
            config.batch_minutes = Some(batches[next]);
        }
        _ => {}
    }
}

fn cycle_string(value: &mut String, choices: &[&str], forward: bool) {
    let index = choices
        .iter()
        .position(|choice| *choice == value)
        .unwrap_or(0);
    let next = if forward {
        (index + 1) % choices.len()
    } else {
        (index + choices.len() - 1) % choices.len()
    };
    *value = choices[next].to_owned();
}

fn edit_config_text(
    config: &mut echomind::config::Config,
    selected: usize,
    character: Option<char>,
) {
    let target = match selected {
        0 => &mut config.default_directory,
        5 => &mut config.ai_model,
        6 => config.api_key.get_or_insert_with(String::new),
        7 => &mut config.live_model,
        12 => config.translate_to.get_or_insert_with(String::new),
        13 => config.custom_vocabulary.get_or_insert_with(String::new),
        _ => return,
    };
    if let Some(character) = character {
        if !character.is_control() {
            target.push(character);
        }
    } else {
        target.pop();
    }
}

fn clear_config_text(config: &mut echomind::config::Config, selected: usize) {
    match selected {
        0 => config.default_directory.clear(),
        5 => config.ai_model.clear(),
        6 => config.api_key = None,
        7 => config.live_model.clear(),
        12 => config.translate_to = None,
        13 => config.custom_vocabulary = None,
        _ => {}
    }
}

fn run_history() -> ExitCode {
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let path = echomind::config::history_file()?;
        let entries = echomind::config::load_history(&path)?;
        if entries.is_empty() {
            println!("No recordings found in history.");
            return Ok(());
        }
        let mut terminal = ratatui::init();
        let browser_result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let mut selected = 0_usize;
            let mut status = String::new();
            loop {
                terminal.draw(|frame| {
                    echomind::ui::render_history_browser(frame, &entries, selected, &status)
                })?;
                if !event::poll(Duration::from_millis(100))? {
                    continue;
                }
                let Event::Key(key) = event::read()? else {
                    continue;
                };
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                match key.code {
                    KeyCode::Up | KeyCode::Char('k') => selected = selected.saturating_sub(1),
                    KeyCode::Down | KeyCode::Char('j') => {
                        selected = (selected + 1).min(entries.len() - 1)
                    }
                    KeyCode::Enter | KeyCode::Char('o') => {
                        status = open_history_path(&entries[selected].file_path);
                    }
                    KeyCode::Char('t') => {
                        let entry = &entries[selected];
                        status = entry
                            .transcript_path
                            .as_deref()
                            .or_else(|| {
                                (entry.r#type.as_deref() == Some("transcript"))
                                    .then_some(entry.file_path.as_str())
                            })
                            .map(open_history_path)
                            .unwrap_or_else(|| {
                                "Selected history item has no linked transcript".into()
                            });
                    }
                    KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                    _ => {}
                }
            }
        })();
        ratatui::restore();
        browser_result?;
        Ok(())
    })();
    report_result(result)
}

fn open_history_path(path: &str) -> String {
    let file = std::path::Path::new(path);
    if !file.exists() {
        return format!("File is missing or was moved: {path}");
    }
    let (program, args): (&str, Vec<&std::ffi::OsStr>) = if cfg!(windows) {
        ("explorer.exe", vec![file.as_os_str()])
    } else if cfg!(target_os = "macos") {
        ("open", vec![file.as_os_str()])
    } else {
        ("xdg-open", vec![file.as_os_str()])
    };
    match ProcessCommand::new(program).args(args).spawn() {
        Ok(_) => format!("Opened {path}"),
        Err(error) => format!("Could not open {path}: {error}"),
    }
}

fn run_install() -> ExitCode {
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let source = std::env::current_exe()?;
        let bin_dir = echomind::config::config_dir()?.join("bin");
        std::fs::create_dir_all(&bin_dir)?;
        let executable_name = if cfg!(windows) {
            "echomind.exe"
        } else {
            "echomind"
        };
        let shorthand_name = if cfg!(windows) { "em.exe" } else { "em" };
        install_binary(&source, &bin_dir.join(executable_name))?;
        install_binary(&source, &bin_dir.join(shorthand_name))?;
        println!(
            "Installed EchoMind and the em shorthand to {}",
            bin_dir.display()
        );
        println!("Add this directory to your PATH to run echomind or em from any terminal.");
        Ok(())
    })();
    report_result(result)
}

fn install_binary(source: &std::path::Path, destination: &std::path::Path) -> std::io::Result<()> {
    if let (Ok(source_path), Ok(destination_path)) = (
        std::fs::canonicalize(source),
        std::fs::canonicalize(destination),
    ) {
        if source_path == destination_path {
            return Ok(());
        }
    }
    let parent = destination
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."));
    std::fs::create_dir_all(parent)?;
    let name = destination
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temporary = parent.join(format!(
        ".{name}.install-{}-{nonce}.tmp",
        std::process::id()
    ));
    let backup = parent.join(format!(".{name}.backup-{}-{nonce}", std::process::id()));
    std::fs::copy(source, &temporary)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o755))?;
    }
    let had_existing = destination.exists();
    if had_existing {
        if let Err(error) = std::fs::rename(destination, &backup) {
            let _ = std::fs::remove_file(&temporary);
            return Err(error);
        }
    }
    if let Err(error) = std::fs::rename(&temporary, destination) {
        let _ = std::fs::remove_file(&temporary);
        if had_existing {
            let _ = std::fs::rename(&backup, destination);
        }
        return Err(error);
    }
    if had_existing {
        std::fs::remove_file(backup)?;
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::{change_config_value, install_binary};
    use echomind::config::Config;
    use std::fs;

    #[test]
    fn config_editor_cycles_provider_and_updates_its_default_model() {
        let mut config = Config::default();
        change_config_value(&mut config, 4, true);
        assert_eq!(config.ai_provider, "openai");
        assert_eq!(config.ai_model, "whisper-1");
    }

    #[test]
    fn config_editor_toggles_features_and_cycles_batch_length() {
        let mut config = Config::default();
        change_config_value(&mut config, 8, true);
        change_config_value(&mut config, 9, true);
        change_config_value(&mut config, 10, true);
        change_config_value(&mut config, 11, true);
        change_config_value(&mut config, 14, true);
        assert_eq!(config.transcription_mode.as_deref(), Some("verbatim"));
        assert!(config.live_transcription_enabled);
        assert!(config.speaker_diarization);
        assert!(config.include_timestamps);
        assert_eq!(config.batch_minutes, Some(15));
    }

    #[test]
    fn installer_replaces_existing_file_without_losing_source() {
        let dir =
            std::env::temp_dir().join(format!("echomind-install-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let source = dir.join("build.exe");
        let destination = dir.join("bin").join("echomind.exe");
        fs::write(&source, b"new executable").unwrap();
        fs::create_dir_all(destination.parent().unwrap()).unwrap();
        fs::write(&destination, b"old executable").unwrap();

        install_binary(&source, &destination).unwrap();
        assert_eq!(fs::read(&source).unwrap(), b"new executable");
        assert_eq!(fs::read(&destination).unwrap(), b"new executable");
        fs::remove_dir_all(dir).unwrap();
    }
}
