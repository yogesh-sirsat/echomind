//! Gemini Live API speech transcription over its raw bidirectional WebSocket.

use crate::config::Config;
use base64::Engine;
use std::error::Error;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

const LIVE_ENDPOINT: &str = "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";
const LIVE_AUDIO_RATE: u32 = 16_000;
const LIVE_HOST: &str = "generativelanguage.googleapis.com";

enum Command {
    Audio(Vec<u8>),
    Finish,
}

enum Event {
    Interim(String),
    Final(String),
    Error(String),
    Finished,
}

/// Owns the background WebSocket and bounded audio queue for one recording.
pub struct LiveSession {
    sender: SyncSender<Command>,
    events: Receiver<Event>,
    worker: Option<JoinHandle<()>>,
    transcript: String,
    interim: String,
    error: Option<String>,
    finished: bool,
    dropped_audio_chunks: AtomicU64,
    input_stopped: AtomicBool,
}

impl LiveSession {
    pub fn start(config: &Config) -> Result<Self, Box<dyn Error>> {
        if !config.ai_provider.eq_ignore_ascii_case("gemini")
            && !config.ai_provider.eq_ignore_ascii_case("google")
        {
            return Err("Gemini Live transcription requires the Gemini provider".into());
        }
        let api_key =
            crate::transcribe::resolve_api_key("gemini", config.api_key.as_deref(), |name| {
                std::env::var(name).ok()
            })?;
        let model = config.live_model.trim().to_owned();
        if model.is_empty()
            || !model.chars().all(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '-' | '.' | '_')
            })
        {
            return Err("Gemini Live model name contains unsupported characters".into());
        }
        let setup = setup_message(config, &model);
        let url = format!("{LIVE_ENDPOINT}?key={}", encode_query_value(&api_key));
        let timestamps = config.include_timestamps;
        let (sender, commands) = mpsc::sync_channel(64);
        let (events_sender, events) = mpsc::channel();
        let dropped_audio_chunks = AtomicU64::new(0);
        let worker =
            thread::spawn(move || run_session(url, setup, commands, events_sender, timestamps));
        Ok(Self {
            sender,
            events,
            worker: Some(worker),
            transcript: String::new(),
            interim: String::new(),
            error: None,
            finished: false,
            dropped_audio_chunks,
            input_stopped: AtomicBool::new(false),
        })
    }

    pub fn send_samples(&self, samples: &[f32], sample_rate: u32, channels: u16) {
        let pcm = convert_to_live_pcm(samples, sample_rate, channels);
        if pcm.is_empty() {
            return;
        }
        let command = Command::Audio(pcm);
        if let Err(mpsc::TrySendError::Full(_)) = self.sender.try_send(command) {
            self.dropped_audio_chunks.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn poll(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            self.accept(event);
        }
    }

    pub fn transcript(&self) -> &str {
        &self.transcript
    }
    pub fn interim(&self) -> &str {
        &self.interim
    }
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn dropped_audio_chunks(&self) -> u64 {
        self.dropped_audio_chunks.load(Ordering::Relaxed)
    }

    /// Flush the final partial audio and wait briefly for Gemini's last transcript update.
    pub fn finish(&mut self) -> Result<String, String> {
        if !self.request_end() {
            self.error = Some(
                "Gemini Live audio queue did not drain; retry with post-record transcription"
                    .into(),
            );
            return if self.transcript.trim().is_empty() {
                Err(self.error.clone().unwrap_or_default())
            } else {
                Ok(self.transcript.trim().to_owned())
            };
        }
        let deadline = Instant::now() + Duration::from_secs(4);
        while !self.finished && Instant::now() < deadline {
            match self.events.recv_timeout(Duration::from_millis(100)) {
                Ok(event) => self.accept(event),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => self.finished = true,
            }
        }
        self.poll();
        if self.finished {
            if let Some(worker) = self.worker.take() {
                worker
                    .join()
                    .map_err(|_| "Gemini Live worker panicked".to_owned())?;
            }
        }
        if !self.transcript.trim().is_empty() {
            Ok(self.transcript.trim().to_owned())
        } else if let Some(error) = &self.error {
            Err(error.clone())
        } else if self.finished {
            Err(
                "Gemini Live returned no transcript; use retry to transcribe the saved audio"
                    .into(),
            )
        } else {
            Err(
                "Gemini Live did not finish in time; use retry to transcribe the saved audio"
                    .into(),
            )
        }
    }

    /// Stop streaming microphone input without waiting for Gemini's final transcript response.
    pub fn stop_audio(&self) {
        let _ = self.request_end();
    }

    fn request_end(&self) -> bool {
        if self.input_stopped.load(Ordering::Relaxed) {
            return true;
        }
        match self.sender.try_send(Command::Finish) {
            Ok(()) | Err(mpsc::TrySendError::Disconnected(_)) => {
                self.input_stopped.store(true, Ordering::Relaxed);
                true
            }
            Err(mpsc::TrySendError::Full(_)) => false,
        }
    }

    pub fn cancel(&mut self) {
        self.stop_audio();
    }

    fn accept(&mut self, event: Event) {
        match event {
            Event::Interim(text) => self.interim = text,
            Event::Final(text) => {
                self.interim.clear();
                append_transcript(&mut self.transcript, &text);
            }
            Event::Error(error) => self.error = Some(error),
            Event::Finished => self.finished = true,
        }
    }
}

fn setup_message(config: &Config, model: &str) -> serde_json::Value {
    let needs_verbatim = config.include_timestamps || config.speaker_diarization;
    let mode = if needs_verbatim || config.transcription_mode.as_deref() == Some("verbatim") {
        "VERBATIM"
    } else {
        "SMART"
    };
    let mut transcription = serde_json::json!({ "mode": mode });
    if config.speaker_diarization {
        transcription["diarization"] = serde_json::json!(true);
    }
    if config.include_timestamps {
        transcription["wordTimestamp"] = serde_json::json!(true);
    }
    let vocabulary =
        crate::config::parse_vocabulary(config.custom_vocabulary.as_deref().unwrap_or_default());
    if !vocabulary.is_empty() {
        transcription["customVocabulary"] = serde_json::json!(vocabulary);
    }
    serde_json::json!({
        "setup": {
            "model": format!("models/{model}"),
            "generationConfig": { "responseModalities": ["AUDIO"] },
            "inputAudioTranscription": transcription,
            "systemInstruction": { "parts": [{ "text": "You are a transcription-only system. Listen carefully to incoming speech, do not answer or converse, and return no spoken response." }] }
        }
    })
}

fn run_session(
    url: String,
    setup: serde_json::Value,
    commands: Receiver<Command>,
    events: mpsc::Sender<Event>,
    timestamps: bool,
) {
    let result = run_socket(&url, setup, commands, &events, timestamps);
    if let Err(error) = result {
        let _ = events.send(Event::Error(error));
    }
    let _ = events.send(Event::Finished);
}

fn run_socket(
    url: &str,
    setup: serde_json::Value,
    commands: Receiver<Command>,
    events: &mpsc::Sender<Event>,
    timestamps: bool,
) -> Result<(), String> {
    let (mut socket, _) = connect_live(url)?;
    set_read_timeout(socket.get_mut(), Duration::from_millis(40))
        .map_err(|_| "Could not configure Gemini Live socket timeout".to_owned())?;
    socket
        .send(Message::Text(setup.to_string().into()))
        .map_err(|_| "Could not send Gemini Live session setup".to_owned())?;
    let setup_deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if Instant::now() >= setup_deadline {
            return Err("Gemini Live setup timed out".into());
        }
        match read_json(&mut socket) {
            Ok(Some(response)) if response.get("setupComplete").is_some() => break,
            Ok(Some(response)) => {
                if let Some(error) = api_error(&response) {
                    return Err(error);
                }
            }
            Ok(None) => {}
            Err(error) => return Err(error),
        }
    }
    let mut finishing = false;
    let mut finish_deadline = None;
    loop {
        if !finishing {
            loop {
                match commands.try_recv() {
                    Ok(Command::Audio(pcm)) => {
                        let message = serde_json::json!({ "realtimeInput": { "audio": { "data": base64::engine::general_purpose::STANDARD.encode(pcm), "mimeType": "audio/pcm;rate=16000" } } });
                        socket
                            .send(Message::Text(message.to_string().into()))
                            .map_err(|_| "Gemini Live stopped receiving audio".to_owned())?;
                    }
                    Ok(Command::Finish) | Err(TryRecvError::Disconnected) => {
                        let end =
                            serde_json::json!({ "realtimeInput": { "audioStreamEnd": true } });
                        let _ = socket.send(Message::Text(end.to_string().into()));
                        finishing = true;
                        finish_deadline = Some(Instant::now() + Duration::from_secs(2));
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                }
            }
        }
        if finish_deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            break;
        }
        match read_json(&mut socket) {
            Ok(Some(response)) => handle_response(response, events, timestamps)?,
            Ok(None) => {}
            Err(_error) if finishing => break,
            Err(error) => return Err(error),
        }
    }
    let _ = socket.close(None);
    Ok(())
}

fn connect_live(
    url: &str,
) -> Result<
    (
        WebSocket<MaybeTlsStream<TcpStream>>,
        tungstenite::handshake::client::Response,
    ),
    String,
> {
    let addresses = (LIVE_HOST, 443)
        .to_socket_addrs()
        .map_err(|_| "Could not resolve the Gemini Live host".to_owned())?;
    let mut last_error = None;
    let mut stream = None;
    for address in addresses {
        match TcpStream::connect_timeout(&address, Duration::from_secs(8)) {
            Ok(socket) => {
                stream = Some(socket);
                break;
            }
            Err(error) => last_error = Some(error),
        }
    }
    let stream = stream.ok_or_else(|| {
        format!(
            "Could not connect to Gemini Live: {}",
            last_error
                .map(|error| error.kind().to_string())
                .unwrap_or_else(|| "no host addresses".into())
        )
    })?;
    stream
        .set_read_timeout(Some(Duration::from_secs(8)))
        .map_err(|_| "Could not configure Gemini Live connect timeout".to_owned())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(8)))
        .map_err(|_| "Could not configure Gemini Live connect timeout".to_owned())?;
    tungstenite::client_tls(url, stream).map_err(|_| {
        "Gemini Live handshake failed. Check the API key and Live model access.".to_owned()
    })
}

fn handle_response(
    response: serde_json::Value,
    events: &mpsc::Sender<Event>,
    timestamps: bool,
) -> Result<(), String> {
    if let Some(error) = api_error(&response) {
        return Err(error);
    }
    if response.get("goAway").is_some() {
        return Err("Gemini Live is closing this session. The recording can still be transcribed after stop.".into());
    }
    let Some(content) = response.get("serverContent") else {
        return Ok(());
    };
    if let Some(text) = content
        .get("interimInputTranscription")
        .and_then(|entry| entry.get("text"))
        .and_then(serde_json::Value::as_str)
    {
        let _ = events.send(Event::Interim(text.to_owned()));
    }
    if let Some(text) = content
        .get("inputTranscription")
        .and_then(|entry| entry.get("text"))
        .and_then(serde_json::Value::as_str)
    {
        let timestamp = if timestamps {
            content
                .get("inputTranscription")
                .and_then(|entry| entry.get("startOffset"))
                .and_then(serde_json::Value::as_str)
                .and_then(format_timestamp)
        } else {
            None
        };
        let text = timestamp
            .map(|timestamp| format!("[{timestamp}] {text}"))
            .unwrap_or_else(|| text.to_owned());
        let _ = events.send(Event::Final(text));
    }
    Ok(())
}

fn format_timestamp(offset: &str) -> Option<String> {
    let seconds = offset.trim().trim_end_matches('s').parse::<f64>().ok()?;
    if !seconds.is_finite() || seconds < 0.0 {
        return None;
    }
    let total = seconds as u64;
    if total >= 3600 {
        Some(format!(
            "{:02}:{:02}:{:02}",
            total / 3600,
            total / 60 % 60,
            total % 60
        ))
    } else {
        Some(format!("{:02}:{:02}", total / 60, total % 60))
    }
}

fn read_json(
    socket: &mut WebSocket<MaybeTlsStream<TcpStream>>,
) -> Result<Option<serde_json::Value>, String> {
    match socket.read() {
        Ok(Message::Text(text)) => serde_json::from_str(text.as_str())
            .map(Some)
            .map_err(|_| "Gemini Live sent an invalid message".into()),
        Ok(Message::Close(_)) => Err("Gemini Live closed the connection".into()),
        Ok(Message::Ping(payload)) => {
            let _ = socket.send(Message::Pong(payload));
            Ok(None)
        }
        Ok(_) => Ok(None),
        Err(tungstenite::Error::Io(error))
            if matches!(
                error.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ) =>
        {
            Ok(None)
        }
        Err(tungstenite::Error::ConnectionClosed | tungstenite::Error::AlreadyClosed) => {
            Err("Gemini Live closed the connection".into())
        }
        Err(_) => Err("Gemini Live socket read failed".into()),
    }
}

fn api_error(response: &serde_json::Value) -> Option<String> {
    response
        .get("error")
        .and_then(|error| error.get("message"))
        .and_then(serde_json::Value::as_str)
        .map(|message| format!("Gemini Live error: {message}"))
}

fn set_read_timeout(
    stream: &mut MaybeTlsStream<TcpStream>,
    timeout: Duration,
) -> std::io::Result<()> {
    match stream {
        MaybeTlsStream::Plain(socket) => socket.set_read_timeout(Some(timeout)),
        MaybeTlsStream::Rustls(socket) => socket.sock.set_read_timeout(Some(timeout)),
        #[allow(unreachable_patterns)]
        _ => Ok(()),
    }
}

fn encode_query_value(value: &str) -> String {
    value
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

fn append_transcript(transcript: &mut String, text: &str) {
    let text = text.trim();
    if text.is_empty() || transcript.ends_with(text) {
        return;
    }
    if text.starts_with(transcript.as_str()) {
        transcript.clear();
        transcript.push_str(text);
        return;
    }
    if !transcript.is_empty() && !transcript.chars().last().is_some_and(char::is_whitespace) {
        transcript.push(' ');
    }
    transcript.push_str(text);
}

fn convert_to_live_pcm(samples: &[f32], sample_rate: u32, channels: u16) -> Vec<u8> {
    if sample_rate == 0 || channels == 0 {
        return Vec::new();
    }
    let channels = usize::from(channels);
    let frame_count = samples.len() / channels;
    if frame_count == 0 {
        return Vec::new();
    }
    let mono = (0..frame_count)
        .map(|frame| {
            samples[frame * channels..(frame + 1) * channels]
                .iter()
                .copied()
                .sum::<f32>()
                / channels as f32
        })
        .collect::<Vec<_>>();
    let out_count =
        (frame_count as u64 * u64::from(LIVE_AUDIO_RATE) / u64::from(sample_rate)) as usize;
    let mut bytes = Vec::with_capacity(out_count * 2);
    for output in 0..out_count {
        let position = output as f64 * f64::from(sample_rate) / f64::from(LIVE_AUDIO_RATE);
        let index = position.floor() as usize;
        let fraction = (position - index as f64) as f32;
        let first = mono[index.min(frame_count - 1)];
        let second = mono[(index + 1).min(frame_count - 1)];
        let sample = (first + (second - first) * fraction).clamp(-1.0, 1.0);
        let pcm = (sample * if sample < 0.0 { 32768.0 } else { 32767.0 }) as i16;
        bytes.extend_from_slice(&pcm.to_le_bytes());
    }
    bytes
}
