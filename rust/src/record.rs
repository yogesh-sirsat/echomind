use crate::audio::AudioCapture;
use crate::clipboard;
use crate::config::{self, Config};
use crate::live::LiveSession;
use crate::transcribe;
use crate::ui::{
    render_live_recording, render_post_record_menu, render_recording_shell,
    render_transcript_review,
};
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use std::error::Error;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn clear_recovery(file: &mut File) -> io::Result<()> {
    file.set_len(0)?;
    file.seek(SeekFrom::Start(0))?;
    file.sync_all()
}

fn recover_interrupted_recording(
    config: &Config,
    recovery_path: &std::path::Path,
) -> Result<(), Box<dyn Error>> {
    let bytes = match fs::read(recovery_path) {
        Ok(bytes) if !bytes.is_empty() => bytes,
        Ok(_) => {
            let _ = fs::remove_file(recovery_path);
            return Ok(());
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    if bytes.starts_with(b"EMR1") && bytes.len() == 10 {
        let _ = fs::remove_file(recovery_path);
        return Ok(());
    }
    let mut terminal = ratatui::init();
    let choice = (|| -> Result<bool, Box<dyn Error>> {
        loop {
            terminal.draw(|frame| render_recording_shell(frame, "An interrupted recording was found.\n\nPress r to recover it as WAV, or d to discard it."))?;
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
                KeyCode::Char('r') | KeyCode::Enter => return Ok(true),
                KeyCode::Char('d') | KeyCode::Esc | KeyCode::Char('q') => return Ok(false),
                _ => {}
            }
        }
    })();
    ratatui::restore();
    if choice? {
        let (sample_rate, channels, data) = if bytes.starts_with(b"EMR1") && bytes.len() >= 10 {
            (
                u32::from_le_bytes(bytes[4..8].try_into()?),
                u16::from_le_bytes(bytes[8..10].try_into()?),
                &bytes[10..],
            )
        } else {
            // The Go recorder stored raw mono f32 samples at 44.1 kHz.
            (44_100, 1, bytes.as_slice())
        };
        if data.len() % 4 != 0 || sample_rate == 0 || channels == 0 {
            return Err("interrupted recording data is incomplete or has an invalid header".into());
        }
        let samples = data
            .chunks_exact(4)
            .map(|chunk| f32::from_le_bytes(chunk.try_into().expect("four-byte sample")))
            .collect::<Vec<_>>();
        if samples.is_empty() {
            return Err("interrupted recording contains no audio samples".into());
        }
        let directory = PathBuf::from(config::expand_path(&config.default_directory));
        fs::create_dir_all(&directory)?;
        let recovered_path = save_recording_at(
            &directory,
            &format!(
                "recovered_{}",
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs()
            ),
            &samples,
            sample_rate,
            channels,
        )?;
        config::add_to_history(
            &config::history_file()?,
            config::HistoryEntry {
                timestamp: rfc3339_now(),
                file_name: recovered_path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                file_path: recovered_path.to_string_lossy().into_owned(),
                format: "wav".into(),
                r#type: Some("audio".into()),
                transcript_path: None,
            },
        )?;
    }
    let _ = fs::remove_file(recovery_path);
    Ok(())
}

pub fn run() -> Result<(), Box<dyn Error>> {
    let config = config::load_config(&config::config_file()?)?;
    let config_directory = config::config_dir()?;
    recover_interrupted_recording(&config, &config_directory.join("recovery.bin"))?;
    let recovery_path = config_directory.join("rust-recovery.bin");
    recover_interrupted_recording(&config, &recovery_path)?;
    let mut capture = AudioCapture::start_default().map_err(io::Error::other)?;
    let mut live = if config.live_transcription_enabled {
        match LiveSession::start(&config) {
            Ok(session) => Some(session),
            Err(error) => {
                eprintln!("Gemini Live unavailable; recording remains available: {error}");
                None
            }
        }
    } else {
        None
    };
    fs::create_dir_all(
        recovery_path
            .parent()
            .unwrap_or_else(|| std::path::Path::new(".")),
    )?;
    let mut recovery = File::create(&recovery_path)?;
    recovery.write_all(b"EMR1")?;
    recovery.write_all(&capture.sample_rate.to_le_bytes())?;
    recovery.write_all(&capture.channels.to_le_bytes())?;
    let mut samples = Vec::new();
    let mut paused = false;
    let mut started = Instant::now();
    let mut prior_elapsed = Duration::ZERO;
    let mut status = format!(
        "Microphone active: {} Hz, {} channel(s)",
        capture.sample_rate, capture.channels
    );
    if live.is_some() {
        status.push_str("\nGemini Live transcription is connecting");
    }

    let mut terminal = ratatui::init();
    let result = run_event_loop(
        &mut terminal,
        &mut capture,
        &mut samples,
        &mut paused,
        &mut started,
        &mut prior_elapsed,
        &mut status,
        &config,
        &mut recovery,
        &mut live,
    );
    ratatui::restore();
    drop(recovery);
    result?;
    let _ = fs::remove_file(recovery_path);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_event_loop(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    capture: &mut AudioCapture,
    samples: &mut Vec<f32>,
    paused: &mut bool,
    started: &mut Instant,
    prior_elapsed: &mut Duration,
    status: &mut String,
    config: &Config,
    recovery: &mut File,
    live: &mut Option<LiveSession>,
) -> Result<(), Box<dyn Error>> {
    loop {
        drain_audio(capture, samples, recovery, live.as_ref())?;
        if let Some(session) = live.as_mut() {
            session.poll();
        }
        let (stream_error_count, stream_error) = capture.stream_errors();
        let elapsed = elapsed_time(*paused, *started, *prior_elapsed);
        terminal.draw(|frame| {
            let live_display = live
                .as_ref()
                .map(|session| {
                    format!(
                        "\nLive transcript: {}\n{}",
                        session.transcript(),
                        session.interim()
                    )
                })
                .unwrap_or_default();
            let live_error = live
                .as_ref()
                .and_then(LiveSession::error)
                .map(|error| format!("\nLive status: {error}"))
                .unwrap_or_default();
            let live_drops = live
                .as_ref()
                .map(LiveSession::dropped_audio_chunks)
                .filter(|count| *count > 0)
                .map(|count| format!("\nLive audio chunks skipped: {count}"))
                .unwrap_or_default();
            let text = format!(
                "{}\nElapsed: {}\nCaptured samples: {}\nDropped callback blocks: {}{}",
                status,
                format_duration(elapsed),
                samples.len(),
                capture.dropped_chunks(),
                stream_error
                    .map(|error| format!("\nMicrophone warning ({stream_error_count}): {error}. Audio may contain gaps."))
                    .unwrap_or_default()
            );
            render_live_recording(
                frame,
                &format!("{text}{live_display}{live_error}{live_drops}"),
                samples,
                &config.waveform_orientation,
            );
        })?;

        if !event::poll(Duration::from_millis(50))? {
            continue;
        }
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        match key.code {
            KeyCode::Char('c') | KeyCode::Esc => {
                clear_recovery(recovery)?;
                if let Some(session) = live.as_mut() {
                    session.cancel();
                }
                return Ok(());
            }
            KeyCode::Char('p') | KeyCode::Char(' ') => {
                if *paused {
                    capture.resume().map_err(io::Error::other)?;
                    *started = Instant::now();
                    *paused = false;
                    *status = "Microphone resumed".into();
                } else {
                    drain_audio(capture, samples, recovery, live.as_ref())?;
                    capture.pause().map_err(io::Error::other)?;
                    *prior_elapsed += started.elapsed();
                    *paused = true;
                    *status = "Microphone paused".into();
                }
            }
            KeyCode::Enter => {
                drain_audio(capture, samples, recovery, live.as_ref())?;
                let elapsed = elapsed_time(*paused, *started, *prior_elapsed);
                if samples.is_empty() {
                    return Err(io::Error::other("no microphone samples were captured").into());
                }
                capture.pause().map_err(io::Error::other)?;
                if let Some(session) = live.as_ref() {
                    session.stop_audio();
                }
                let selection =
                    run_post_record_menu(terminal, elapsed, capture.dropped_chunks(), config)?;
                let choice = selection.choice;
                if choice == PostRecordChoice::Discard {
                    if let Some(session) = live.as_mut() {
                        session.cancel();
                    }
                    clear_recovery(recovery)?;
                    return Ok(());
                }
                let wants_transcription = matches!(
                    choice,
                    PostRecordChoice::TranscribeOnly | PostRecordChoice::SaveAndTranscribe
                );
                let live_transcript = if wants_transcription {
                    live.as_mut().map(LiveSession::finish)
                } else {
                    if let Some(session) = live.as_mut() {
                        session.cancel();
                    }
                    None
                };
                let mut save_warning = None;
                let audio_path = match choice {
                    PostRecordChoice::Save | PostRecordChoice::SaveAndTranscribe => {
                        match save_recording(
                            samples,
                            capture.sample_rate,
                            capture.channels,
                            &selection,
                        ) {
                            Ok(path) => Some(path),
                            Err(error)
                                if selection.format != "wav"
                                    && error.kind() == io::ErrorKind::NotFound
                                    && error.to_string().contains("requires ffmpeg on PATH") =>
                            {
                                let wav_selection = PostRecordSelection {
                                    choice: selection.choice,
                                    file_name: selection.file_name.clone(),
                                    directory: selection.directory.clone(),
                                    format: "wav".into(),
                                    quality: selection.quality.clone(),
                                };
                                let path = save_recording(
                                    samples,
                                    capture.sample_rate,
                                    capture.channels,
                                    &wav_selection,
                                )?;
                                save_warning = Some(format!(
                                    "{} export needs ffmpeg; saved WAV instead: {}",
                                    selection.format.to_ascii_uppercase(),
                                    path.display()
                                ));
                                Some(path)
                            }
                            Err(error) => return Err(error.into()),
                        }
                    }
                    _ => None,
                };
                let temporary_audio = if wants_transcription && audio_path.is_none() {
                    Some(save_temporary_recording(
                        samples,
                        capture.sample_rate,
                        capture.channels,
                    )?)
                } else {
                    None
                };
                let transcript_result = if wants_transcription {
                    let source = audio_path
                        .as_deref()
                        .or_else(|| temporary_audio.as_ref().map(|temp| temp.path.as_path()))
                        .ok_or("no audio source available for transcription")?;
                    let transcript = live_transcript
                        .as_ref()
                        .and_then(|result| result.as_ref().ok())
                        .filter(|text| !text.trim().is_empty())
                        .cloned();
                    let text = match transcript {
                        Some(text) => Ok(text),
                        None => transcribe_with_progress(terminal, config, source),
                    };
                    text.and_then(|text| {
                        match run_transcript_review(terminal, &text, config, Some(source))? {
                            Some((format, reviewed)) => save_transcript_for_recording(
                                audio_path.as_deref(),
                                config,
                                &reviewed,
                                format,
                            )
                            .map(Some)
                            .map_err(|error| -> Box<dyn Error> { Box::new(error) }),
                            None => Ok(None),
                        }
                    })
                } else {
                    Ok(None)
                };
                let transcript_path = transcript_result.as_ref().ok().and_then(Option::as_ref);
                if let Some(path) = &audio_path {
                    config::add_to_history(
                        &config::history_file()?,
                        config::HistoryEntry {
                            timestamp: rfc3339_now(),
                            file_name: path
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into_owned(),
                            file_path: path.to_string_lossy().into_owned(),
                            format: path
                                .extension()
                                .and_then(|extension| extension.to_str())
                                .unwrap_or("wav")
                                .to_owned(),
                            r#type: Some("audio".into()),
                            transcript_path: transcript_path
                                .map(|path| path.to_string_lossy().into_owned()),
                        },
                    )?;
                }
                if audio_path.is_some() || transcript_result.is_ok() {
                    clear_recovery(recovery)?;
                }
                if let Some(path) = transcript_path {
                    config::add_to_history(
                        &config::history_file()?,
                        config::HistoryEntry {
                            timestamp: rfc3339_now(),
                            file_name: path
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into_owned(),
                            file_path: path.to_string_lossy().into_owned(),
                            format: path
                                .extension()
                                .and_then(|ext| ext.to_str())
                                .unwrap_or("txt")
                                .to_owned(),
                            r#type: Some("transcript".into()),
                            transcript_path: None,
                        },
                    )?;
                }
                let mut done = match (&audio_path, &transcript_result) {
                    (Some(audio), Ok(Some(transcript))) => format!(
                        "Saved audio and transcript: {} | {}",
                        audio.display(),
                        transcript.display()
                    ),
                    (Some(audio), Ok(None)) => format!(
                        "Saved {} after {}",
                        audio.display(),
                        format_duration(elapsed)
                    ),
                    (Some(audio), Err(error)) => format!(
                        "Saved {}, but transcription failed: {error}",
                        audio.display()
                    ),
                    (None, Ok(Some(transcript))) => {
                        format!("Transcript saved to {}", transcript.display())
                    }
                    (None, Ok(None)) => "Transcript discarded".into(),
                    (None, Err(error)) => format!("Transcription failed: {error}"),
                };
                let has_save_warning = save_warning.is_some();
                if let Some(warning) = save_warning {
                    done = format!("{warning}\n{done}");
                }
                terminal.draw(|frame| render_recording_shell(frame, &done))?;
                std::thread::sleep(if has_save_warning {
                    Duration::from_secs(3)
                } else {
                    Duration::from_millis(900)
                });
                transcript_result?;
                return Ok(());
            }
            _ => {}
        }
    }
}

fn drain_audio(
    capture: &AudioCapture,
    samples: &mut Vec<f32>,
    recovery: &mut File,
    live: Option<&LiveSession>,
) -> Result<(), String> {
    while let Some(chunk) = capture.try_next_samples()? {
        if let Some(session) = live {
            session.send_samples(&chunk, capture.sample_rate, capture.channels);
        }
        for sample in &chunk {
            recovery
                .write_all(&sample.to_le_bytes())
                .map_err(|error| error.to_string())?;
        }
        samples.extend(chunk);
    }
    Ok(())
}

fn elapsed_time(paused: bool, started: Instant, prior: Duration) -> Duration {
    if paused {
        prior
    } else {
        prior + started.elapsed()
    }
}

fn format_duration(duration: Duration) -> String {
    let seconds = duration.as_secs();
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

pub fn rfc3339_now() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    rfc3339_from_unix(seconds)
}

fn rfc3339_from_unix(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let day_seconds = seconds % 86_400;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        day_seconds / 3_600,
        (day_seconds % 3_600) / 60,
        day_seconds % 60
    )
}

fn save_recording(
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
    selection: &PostRecordSelection,
) -> io::Result<PathBuf> {
    let directory = PathBuf::from(config::expand_path(&selection.directory));
    fs::create_dir_all(&directory)?;
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let stem = if selection.file_name.trim().is_empty() {
        format!("recording_{timestamp}")
    } else {
        selection.file_name.trim().to_owned()
    };
    if stem.contains('/') || stem.contains('\\') || stem == "." || stem == ".." {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "recording name must not contain path separators",
        ));
    }
    save_recording_with_options(
        &directory,
        &stem,
        &selection.format,
        &selection.quality,
        samples,
        sample_rate,
        channels,
    )
}

fn save_recording_with_options(
    directory: &std::path::Path,
    stem: &str,
    format: &str,
    quality: &str,
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
) -> io::Result<PathBuf> {
    if format == "wav" {
        return save_recording_at(directory, stem, samples, sample_rate, channels);
    }
    if !matches!(format, "mp3" | "flac") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("unsupported recording format: {format}"),
        ));
    }
    let wav = encode_wav(samples, sample_rate, channels)?;
    for suffix in 0..10_000_u32 {
        let name = if suffix == 0 {
            format!("{stem}.{format}")
        } else {
            format!("{stem}_{suffix:02}.{format}")
        };
        let destination = directory.join(name);
        if destination.exists() {
            continue;
        }
        let temporary = directory.join(format!(
            ".echomind-{}-{}.{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos(),
            format
        ));
        let codec_args = if format == "mp3" {
            vec![
                "-codec:a",
                "libmp3lame",
                "-b:a",
                match quality {
                    "low" => "64k",
                    "high" => "192k",
                    _ => "128k",
                },
            ]
        } else {
            vec![
                "-codec:a",
                "flac",
                "-compression_level",
                match quality {
                    "low" => "0",
                    "high" => "8",
                    _ => "5",
                },
            ]
        };
        let mut child = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "wav",
                "-i",
                "pipe:0",
            ])
            .args(codec_args)
            .arg(&temporary)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("{format} recording export requires ffmpeg on PATH: {error}"),
                )
            })?;
        if let Some(mut stdin) = child.stdin.take() {
            if let Err(error) = stdin.write_all(&wav) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = fs::remove_file(&temporary);
                return Err(error);
            }
        }
        let output = child.wait_with_output()?;
        if !output.status.success() {
            let _ = fs::remove_file(&temporary);
            return Err(io::Error::other(format!(
                "ffmpeg could not encode {format}: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        match fs::hard_link(&temporary, &destination) {
            Ok(()) => {
                let _ = fs::remove_file(temporary);
                return Ok(destination);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                let _ = fs::remove_file(temporary);
            }
            Err(error) => {
                let _ = fs::remove_file(temporary);
                return Err(error);
            }
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not allocate an unused recording filename",
    ))
}

fn save_recording_at(
    directory: &std::path::Path,
    stem: &str,
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
) -> io::Result<PathBuf> {
    let wav = encode_wav(samples, sample_rate, channels)?;
    for suffix in 0..10_000_u32 {
        let name = if suffix == 0 {
            format!("{stem}.wav")
        } else {
            format!("{stem}_{suffix:02}.wav")
        };
        let path = directory.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                if let Err(error) = file.write_all(&wav) {
                    let _ = fs::remove_file(&path);
                    return Err(error);
                }
                if let Err(error) = file.sync_all() {
                    drop(file);
                    let _ = fs::remove_file(&path);
                    return Err(error);
                }
                return Ok(path);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not find an unused recording filename",
    ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PostRecordChoice {
    Save,
    TranscribeOnly,
    SaveAndTranscribe,
    Discard,
}

struct PostRecordSelection {
    choice: PostRecordChoice,
    file_name: String,
    directory: String,
    format: String,
    quality: String,
}

fn run_post_record_menu(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    elapsed: Duration,
    dropped_chunks: u64,
    config: &Config,
) -> Result<PostRecordSelection, Box<dyn Error>> {
    let mut selected = 0_usize;
    let mut format = config.default_format.to_ascii_lowercase();
    let mut quality = config.default_quality.to_ascii_lowercase();
    let mut directory = config.default_directory.clone();
    let mut file_name = format!(
        "recording_{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
    );
    loop {
        terminal.draw(|frame| {
            render_post_record_menu(
                frame,
                elapsed,
                selected,
                dropped_chunks,
                &crate::ui::RecordingSavePreview {
                    file_name: &file_name,
                    directory: &directory,
                    format: &format,
                    quality: &quality,
                },
            )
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
            KeyCode::Up | KeyCode::Char('k') => selected = (selected + 3) % 4,
            KeyCode::Down | KeyCode::Char('j') => selected = (selected + 1) % 4,
            KeyCode::Char('f') => cycle_option(&mut format, &["wav", "mp3", "flac"]),
            KeyCode::Char('q') => cycle_option(&mut quality, &["low", "medium", "high"]),
            KeyCode::Char('n') => {
                if let Some(value) = run_text_prompt(terminal, "Recording file name", &file_name)? {
                    file_name = value;
                }
            }
            KeyCode::Char('a') => {
                if let Some(value) = run_text_prompt(terminal, "Recording folder", &directory)? {
                    directory = value;
                }
            }
            KeyCode::Char('s') => {
                return Ok(PostRecordSelection {
                    choice: PostRecordChoice::Save,
                    file_name,
                    directory,
                    format,
                    quality,
                });
            }
            KeyCode::Char('t') => {
                return Ok(PostRecordSelection {
                    choice: PostRecordChoice::TranscribeOnly,
                    file_name,
                    directory,
                    format,
                    quality,
                });
            }
            KeyCode::Char('b') => {
                return Ok(PostRecordSelection {
                    choice: PostRecordChoice::SaveAndTranscribe,
                    file_name,
                    directory,
                    format,
                    quality,
                });
            }
            KeyCode::Char('d') | KeyCode::Esc | KeyCode::Char('x') => {
                return Ok(PostRecordSelection {
                    choice: PostRecordChoice::Discard,
                    file_name,
                    directory,
                    format,
                    quality,
                });
            }
            KeyCode::Enter => {
                let choice = match selected {
                    0 => PostRecordChoice::Save,
                    1 => PostRecordChoice::TranscribeOnly,
                    2 => PostRecordChoice::SaveAndTranscribe,
                    _ => PostRecordChoice::Discard,
                };
                return Ok(PostRecordSelection {
                    choice,
                    file_name,
                    directory,
                    format,
                    quality,
                });
            }
            _ => {}
        }
    }
}

fn cycle_option(value: &mut String, choices: &[&str]) {
    let index = choices
        .iter()
        .position(|choice| *choice == value)
        .unwrap_or(0);
    *value = choices[(index + 1) % choices.len()].to_owned();
}

fn run_text_prompt(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    title: &str,
    initial: &str,
) -> Result<Option<String>, Box<dyn Error>> {
    let mut value = initial.to_owned();
    loop {
        terminal.draw(|frame| {
            let text = format!("{title}\n\n{value}\n\nType to edit | Backspace: erase | Enter: accept | Esc: cancel");
            frame.render_widget(ratatui::widgets::Paragraph::new(text).block(ratatui::widgets::Block::default().borders(ratatui::widgets::Borders::ALL)), frame.area());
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
            KeyCode::Enter => return Ok(Some(value.trim().to_owned())),
            KeyCode::Esc => return Ok(None),
            KeyCode::Backspace => {
                value.pop();
            }
            KeyCode::Char(character) if !character.is_control() => value.push(character),
            _ => {}
        }
    }
}

fn run_transcript_review(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    transcript: &str,
    config: &Config,
    audio_path: Option<&std::path::Path>,
) -> Result<Option<(&'static str, String)>, Box<dyn Error>> {
    let original = transcript.to_owned();
    let mut working = original.clone();
    let mut selected = 0_usize;
    let mut scroll = 0_u16;
    let mut status = String::new();
    loop {
        terminal
            .draw(|frame| render_transcript_review(frame, &working, selected, scroll, &status))?;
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
            KeyCode::Up | KeyCode::Char('k') => scroll = scroll.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => scroll = scroll.saturating_add(1),
            KeyCode::Left => selected = (selected + 2) % 3,
            KeyCode::Right => selected = (selected + 1) % 3,
            KeyCode::Char('t') => return Ok(Some(("txt", working))),
            KeyCode::Char('m') => return Ok(Some(("md", working))),
            KeyCode::Char('d') | KeyCode::Esc | KeyCode::Char('q') => return Ok(None),
            KeyCode::Char('c') => {
                status = match clipboard::copy_text(&working) {
                    Ok(()) => "Copied transcript to clipboard".into(),
                    Err(error) => error,
                }
            }
            KeyCode::Char('o') => {
                working.clone_from(&original);
                status = "Restored original transcript".into();
                scroll = 0;
            }
            KeyCode::Char('u') | KeyCode::Char('p') => {
                let action = if key.code == KeyCode::Char('u') {
                    "summarize"
                } else {
                    "polish"
                };
                match process_text_with_progress(terminal, config, action, &working) {
                    Ok(text) => {
                        working = text;
                        status = format!("Gemini {action} complete");
                        scroll = 0;
                    }
                    Err(error) => status = format!("Gemini {action} failed: {error}"),
                }
            }
            KeyCode::Char('r') => match audio_path {
                Some(path) => match transcribe_with_progress(terminal, config, path) {
                    Ok(text) => {
                        working = text;
                        status = "Transcript refreshed from source audio".into();
                        scroll = 0;
                    }
                    Err(error) => status = format!("Retry failed: {error}"),
                },
                None => {
                    status = "Retry is unavailable because the source audio was not saved".into()
                }
            },
            KeyCode::Enter => {
                return Ok(match selected {
                    0 => Some(("txt", working)),
                    1 => Some(("md", working)),
                    _ => None,
                });
            }
            _ => {}
        }
    }
}

/// Let a user review a generated transcript and optionally save it with a history entry.
pub fn review_transcript_and_save(
    config: &Config,
    transcript: &str,
    audio_path: Option<&std::path::Path>,
) -> Result<Option<PathBuf>, Box<dyn Error>> {
    let mut terminal = ratatui::init();
    let result = (|| -> Result<Option<PathBuf>, Box<dyn Error>> {
        let Some((format, reviewed)) =
            run_transcript_review(&mut terminal, transcript, config, audio_path)?
        else {
            return Ok(None);
        };
        let path = save_transcript_for_recording(audio_path, config, &reviewed, format)?;
        config::add_to_history(
            &config::history_file()?,
            config::HistoryEntry {
                timestamp: rfc3339_now(),
                file_name: path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                file_path: path.to_string_lossy().into_owned(),
                format: format.to_owned(),
                r#type: Some("transcript".into()),
                transcript_path: None,
            },
        )?;
        Ok(Some(path))
    })();
    ratatui::restore();
    result
}

enum TranscriptionProgressEvent {
    Batch(usize, usize),
    Finished(Result<String, String>),
}

fn transcribe_with_progress(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    config: &Config,
    audio_path: &std::path::Path,
) -> Result<String, Box<dyn Error>> {
    let config = config.clone();
    let audio_path = audio_path.to_path_buf();
    let provider_label = config.ai_provider.clone();
    let (sender, receiver) = mpsc::channel::<TranscriptionProgressEvent>();
    let worker = std::thread::spawn(move || {
        let progress_sender = sender.clone();
        let result = transcribe::transcribe_file_with_progress(
            &config,
            &audio_path,
            None,
            move |current, total| {
                let _ = progress_sender.send(TranscriptionProgressEvent::Batch(current, total));
            },
        )
        .map_err(|error| error.to_string());
        let _ = sender.send(TranscriptionProgressEvent::Finished(result));
    });
    let spinner = ["|", "/", "-", "\\"];
    let mut frame_index = 0;
    let mut batch_status = String::from("Preparing audio…");
    let result = loop {
        let status = format!(
            "{} Transcribing with {}. {}",
            spinner[frame_index % spinner.len()],
            provider_label,
            batch_status
        );
        terminal.draw(|frame| render_recording_shell(frame, &status))?;
        frame_index += 1;
        match receiver.recv_timeout(Duration::from_millis(120)) {
            Ok(TranscriptionProgressEvent::Batch(current, total)) => {
                batch_status = if total > 1 {
                    format!("Batch {current} of {total}")
                } else {
                    String::from("One audio request")
                };
            }
            Ok(TranscriptionProgressEvent::Finished(result)) => break result,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                break Err("transcription worker stopped unexpectedly".into());
            }
        }
    };
    worker.join().map_err(|_| "transcription worker panicked")?;
    result.map_err(|error| io::Error::other(error).into())
}

fn process_text_with_progress(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    config: &Config,
    action: &str,
    transcript: &str,
) -> Result<String, Box<dyn Error>> {
    let config = config.clone();
    let action = action.to_owned();
    let worker_action = action.clone();
    let transcript = transcript.to_owned();
    let (sender, receiver) = mpsc::channel::<Result<String, String>>();
    let worker = std::thread::spawn(move || {
        let result = transcribe::process_transcript(&config, &worker_action, &transcript)
            .map_err(|error| error.to_string());
        let _ = sender.send(result);
    });
    let spinner = ["|", "/", "-", "\\"];
    let mut index = 0;
    let result = loop {
        let status = format!(
            "{} Gemini {action} in progress...",
            spinner[index % spinner.len()]
        );
        terminal.draw(|frame| render_recording_shell(frame, &status))?;
        index += 1;
        match receiver.recv_timeout(Duration::from_millis(120)) {
            Ok(result) => break result,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                break Err("Gemini text worker stopped unexpectedly".into());
            }
        }
    };
    worker.join().map_err(|_| "Gemini text worker panicked")?;
    result.map_err(|error| io::Error::other(error).into())
}

struct TemporaryAudio {
    path: PathBuf,
}

impl Drop for TemporaryAudio {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn save_temporary_recording(
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
) -> io::Result<TemporaryAudio> {
    let bytes = encode_wav(samples, sample_rate, channels)?;
    let dir = std::env::temp_dir();
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    for suffix in 0..100_u8 {
        let path = dir.join(format!(
            "echomind-record-{}-{nonce}-{suffix}.wav",
            std::process::id()
        ));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                if let Err(error) = file.write_all(&bytes) {
                    let _ = fs::remove_file(&path);
                    return Err(error);
                }
                return Ok(TemporaryAudio { path });
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not allocate a temporary audio filename",
    ))
}

fn save_transcript_for_recording(
    audio_path: Option<&std::path::Path>,
    config: &Config,
    transcript: &str,
    format: &str,
) -> io::Result<PathBuf> {
    let parent = audio_path
        .and_then(std::path::Path::parent)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(config::expand_path(&config.default_directory)));
    fs::create_dir_all(&parent)?;
    let base = audio_path
        .and_then(std::path::Path::file_stem)
        .and_then(|name| name.to_str())
        .map(|stem| format!("{stem}_transcript"))
        .unwrap_or_else(|| {
            let seconds = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            format!("transcript_{seconds}")
        });
    let content = if format == "md" {
        format!(
            "# Transcript\n\n*Generated: {} | Engine: {} ({})*\n\n{}\n",
            rfc3339_now(),
            config.ai_provider,
            config.ai_model,
            transcript.trim()
        )
    } else {
        format!("{}\n", transcript.trim())
    };
    for suffix in 0..10_000_u32 {
        let name = if suffix == 0 {
            format!("{base}.{format}")
        } else {
            format!("{base}_{suffix:02}.{format}")
        };
        let path = parent.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                if let Err(error) = file.write_all(content.as_bytes()) {
                    let _ = fs::remove_file(&path);
                    return Err(error);
                }
                if let Err(error) = file.sync_all() {
                    drop(file);
                    let _ = fs::remove_file(&path);
                    return Err(error);
                }
                return Ok(path);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not find an unused transcript filename",
    ))
}

fn encode_wav(samples: &[f32], sample_rate: u32, channels: u16) -> io::Result<Vec<u8>> {
    if channels == 0 || sample_rate == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "sample rate and channel count must be positive",
        ));
    }
    if samples.len() % usize::from(channels) != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "sample count must contain complete audio frames",
        ));
    }
    let data_len = samples
        .len()
        .checked_mul(2)
        .and_then(|len| u32::try_from(len).ok())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "audio is too large for a WAV file",
            )
        })?;
    let riff_len = 36_u32.checked_add(data_len).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "audio is too large for a WAV file",
        )
    })?;
    let byte_rate = sample_rate
        .checked_mul(u32::from(channels))
        .and_then(|rate| rate.checked_mul(2))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid WAV byte rate"))?;
    let block_align = channels
        .checked_mul(2)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid WAV channel count"))?;
    let mut wav = Vec::with_capacity(44 + data_len as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_len.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&channels.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&block_align.to_le_bytes());
    wav.extend_from_slice(&16_u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        let bounded = sample.clamp(-1.0, 1.0);
        let scaled = if bounded < 0.0 {
            bounded * 32768.0
        } else {
            bounded * 32767.0
        };
        wav.extend_from_slice(&(scaled as i16).to_le_bytes());
    }
    Ok(wav)
}

#[cfg(test)]
mod tests {
    use super::{encode_wav, save_recording_at, save_transcript_for_recording};
    use crate::config::Config;
    use std::fs;

    #[test]
    fn writes_pcm_wav_header_and_samples() {
        let wav = encode_wav(&[-1.0, 0.0, 1.0], 44_100, 1).unwrap();
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 6);
        assert_eq!(
            i16::from_le_bytes(wav[44..46].try_into().unwrap()),
            i16::MIN
        );
        assert_eq!(
            i16::from_le_bytes(wav[48..50].try_into().unwrap()),
            i16::MAX
        );
    }

    #[test]
    fn rejects_invalid_wav_format() {
        assert!(encode_wav(&[], 0, 1).is_err());
        assert!(encode_wav(&[], 44_100, 0).is_err());
        assert!(encode_wav(&[0.1], 44_100, 2).is_err());
    }

    #[test]
    fn recording_filename_does_not_overwrite_existing_audio() {
        let dir = std::env::temp_dir().join(format!("echomind-name-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let first = save_recording_at(&dir, "recording_123", &[0.0], 44_100, 1).unwrap();
        let second = save_recording_at(&dir, "recording_123", &[0.5], 44_100, 1).unwrap();
        assert_ne!(first, second);
        assert_eq!(fs::read(&first).unwrap()[44..], [0, 0]);
        assert_eq!(
            i16::from_le_bytes(fs::read(&second).unwrap()[44..46].try_into().unwrap()),
            16_383
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn transcript_saving_uses_collision_safe_name_next_to_audio() {
        let dir =
            std::env::temp_dir().join(format!("echomind-transcript-save-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let audio = dir.join("recording.wav");
        let existing = dir.join("recording_transcript.txt");
        fs::write(&existing, "keep me").unwrap();

        let saved = save_transcript_for_recording(
            Some(&audio),
            &Config::default(),
            "hello transcript",
            "txt",
        )
        .unwrap();
        assert_eq!(saved, dir.join("recording_transcript_01.txt"));
        assert_eq!(fs::read_to_string(&existing).unwrap(), "keep me");
        assert_eq!(fs::read_to_string(saved).unwrap(), "hello transcript\n");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn markdown_transcripts_include_model_metadata() {
        let dir =
            std::env::temp_dir().join(format!("echomind-transcript-md-{}", std::process::id()));
        let config = Config {
            default_directory: dir.to_string_lossy().into_owned(),
            ai_provider: "gemini".into(),
            ai_model: "gemini-transcribe-1".into(),
            ..Config::default()
        };
        let saved = save_transcript_for_recording(None, &config, "hello transcript", "md").unwrap();
        let text = fs::read_to_string(saved).unwrap();
        assert!(text.starts_with("# Transcript\n\n*Generated:"));
        assert!(text.contains("Engine: gemini (gemini-transcribe-1)"));
        assert!(text.ends_with("hello transcript\n"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn history_timestamp_uses_go_compatible_rfc3339_utc() {
        assert_eq!(super::rfc3339_from_unix(0), "1970-01-01T00:00:00Z");
        assert_eq!(super::rfc3339_from_unix(1_767_000_000).len(), 20);
    }
}
