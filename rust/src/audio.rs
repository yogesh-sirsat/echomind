//! Small CPAL capture adapter. The callback never waits for the application thread.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};

const CALLBACK_QUEUE_CHUNKS: usize = 16;

fn i16_to_f32(sample: i16) -> f32 {
    (sample as f32 / i16::MAX as f32).clamp(-1.0, 1.0)
}

fn u16_to_f32(sample: u16) -> f32 {
    (sample as f32 / u16::MAX as f32) * 2.0 - 1.0
}

pub struct AudioCapture {
    stream: Stream,
    chunks: Receiver<Vec<f32>>,
    dropped_chunks: Arc<AtomicU64>,
    stream_errors: Arc<StreamErrors>,
    pub sample_rate: u32,
    pub channels: u16,
}

#[derive(Default)]
struct StreamErrors {
    count: AtomicU64,
    latest: Mutex<Option<String>>,
}

impl AudioCapture {
    /// Start capture from the operating system's default input device.
    pub fn start_default() -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .ok_or_else(|| "no default microphone is available".to_owned())?;
        let supported = device
            .default_input_config()
            .map_err(|error| format!("could not read microphone format: {error}"))?;
        let sample_rate = supported.sample_rate();
        let channels = supported.channels();
        let config: cpal::StreamConfig = supported.into();
        let (sender, chunks) = mpsc::sync_channel(CALLBACK_QUEUE_CHUNKS);
        let dropped_chunks = Arc::new(AtomicU64::new(0));
        let stream_errors = Arc::new(StreamErrors::default());
        let stream = build_stream(
            &device,
            &config,
            supported.sample_format(),
            sender,
            Arc::clone(&dropped_chunks),
            Arc::clone(&stream_errors),
        )?;
        stream
            .play()
            .map_err(|error| format!("could not start microphone: {error}"))?;

        Ok(Self {
            stream,
            chunks,
            dropped_chunks,
            stream_errors,
            sample_rate,
            channels,
        })
    }

    /// Receive one callback-sized sample block without blocking.
    pub fn try_next_samples(&self) -> Result<Option<Vec<f32>>, String> {
        match self.chunks.try_recv() {
            Ok(samples) => Ok(Some(samples)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err("microphone sample stream ended".into()),
        }
    }

    /// Number of callback blocks skipped because the consumer queue was full.
    pub fn dropped_chunks(&self) -> u64 {
        self.dropped_chunks.load(Ordering::Relaxed)
    }

    /// Return the number of backend stream warnings and the most recent message.
    pub fn stream_errors(&self) -> (u64, Option<String>) {
        let latest = self
            .stream_errors
            .latest
            .lock()
            .ok()
            .and_then(|message| message.clone());
        (self.stream_errors.count.load(Ordering::Relaxed), latest)
    }

    /// Pause microphone capture while keeping the stream available to resume.
    pub fn pause(&self) -> Result<(), String> {
        self.stream
            .pause()
            .map_err(|error| format!("could not pause microphone: {error}"))
    }

    pub fn resume(&self) -> Result<(), String> {
        self.stream
            .play()
            .map_err(|error| format!("could not resume microphone: {error}"))
    }
}

fn build_stream(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    format: SampleFormat,
    sender: SyncSender<Vec<f32>>,
    dropped: Arc<AtomicU64>,
    stream_errors: Arc<StreamErrors>,
) -> Result<Stream, String> {
    macro_rules! make_stream {
        ($sample:ty, $convert:expr) => {{
            let sender = sender;
            let dropped = dropped;
            let stream_errors = stream_errors;
            device.build_input_stream(
                config.clone(),
                move |input: &[$sample], _| {
                    let samples: Vec<f32> = input.iter().copied().map($convert).collect();
                    if sender.try_send(samples).is_err() {
                        dropped.fetch_add(1, Ordering::Relaxed);
                    }
                },
                move |error| {
                    stream_errors.count.fetch_add(1, Ordering::Relaxed);
                    if let Ok(mut latest) = stream_errors.latest.lock() {
                        *latest = Some(error.to_string());
                    }
                },
                None,
            )
        }};
    }

    let result = match format {
        SampleFormat::F32 => make_stream!(f32, |sample: f32| sample),
        SampleFormat::I16 => make_stream!(i16, i16_to_f32),
        SampleFormat::U16 => make_stream!(u16, u16_to_f32),
        other => {
            return Err(format!(
                "microphone sample format {other:?} is not supported yet"
            ));
        }
    };
    result.map_err(|error| format!("could not open microphone: {error}"))
}

#[cfg(test)]
mod tests {
    use super::{i16_to_f32, u16_to_f32};

    #[test]
    fn integer_audio_formats_map_to_normalized_float_range() {
        assert_eq!(i16_to_f32(i16::MIN), -1.0);
        assert_eq!(i16_to_f32(0), 0.0);
        assert_eq!(i16_to_f32(i16::MAX), 1.0);
        assert_eq!(u16_to_f32(0), -1.0);
        assert!(u16_to_f32(u16::MAX / 2).abs() < 0.0001);
        assert_eq!(u16_to_f32(u16::MAX), 1.0);
    }
}
