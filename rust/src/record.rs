use crate::audio::AudioCapture;
use crate::config::{self, Config};
use crate::ui::render_recording_shell;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use std::error::Error;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub fn run() -> Result<(), Box<dyn Error>> {
    let config = config::load_config(&config::config_file()?)?;
    let mut capture = AudioCapture::start_default().map_err(io::Error::other)?;
    let mut samples = Vec::new();
    let mut paused = false;
    let mut started = Instant::now();
    let mut prior_elapsed = Duration::ZERO;
    let mut status = format!(
        "Microphone active: {} Hz, {} channel(s)",
        capture.sample_rate, capture.channels
    );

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
    );
    ratatui::restore();
    result?;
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
) -> Result<(), Box<dyn Error>> {
    loop {
        drain_audio(capture, samples)?;
        let elapsed = elapsed_time(*paused, *started, *prior_elapsed);
        terminal.draw(|frame| {
            let text = format!(
                "{}\nElapsed: {}\nCaptured samples: {}\nDropped callback blocks: {}",
                status,
                format_duration(elapsed),
                samples.len(),
                capture.dropped_chunks()
            );
            render_recording_shell(frame, &text);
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
            KeyCode::Char('c') | KeyCode::Esc => return Ok(()),
            KeyCode::Char('p') | KeyCode::Char(' ') => {
                if *paused {
                    capture.resume().map_err(io::Error::other)?;
                    *started = Instant::now();
                    *paused = false;
                    *status = "Microphone resumed".into();
                } else {
                    drain_audio(capture, samples)?;
                    capture.pause().map_err(io::Error::other)?;
                    *prior_elapsed += started.elapsed();
                    *paused = true;
                    *status = "Microphone paused".into();
                }
            }
            KeyCode::Enter => {
                drain_audio(capture, samples)?;
                let elapsed = elapsed_time(*paused, *started, *prior_elapsed);
                if samples.is_empty() {
                    return Err(io::Error::other("no microphone samples were captured").into());
                }
                let path = save_recording(config, samples, capture.sample_rate, capture.channels)?;
                *status = format!(
                    "Saved {} after {}",
                    path.display(),
                    format_duration(elapsed)
                );
                terminal.draw(|frame| render_recording_shell(frame, status))?;
                std::thread::sleep(Duration::from_millis(900));
                return Ok(());
            }
            _ => {}
        }
    }
}

fn drain_audio(capture: &AudioCapture, samples: &mut Vec<f32>) -> Result<(), String> {
    while let Some(chunk) = capture.try_next_samples()? {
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

fn save_recording(
    config: &Config,
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
) -> io::Result<PathBuf> {
    let directory = PathBuf::from(config::expand_path(&config.default_directory));
    fs::create_dir_all(&directory)?;
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let path = directory.join(format!("recording_{timestamp}.wav"));
    fs::write(&path, encode_wav(samples, sample_rate, channels)?)?;
    Ok(path)
}

fn encode_wav(samples: &[f32], sample_rate: u32, channels: u16) -> io::Result<Vec<u8>> {
    if channels == 0 || sample_rate == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "sample rate and channel count must be positive",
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
    use super::encode_wav;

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
    }
}
