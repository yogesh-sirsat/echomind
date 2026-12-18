use crate::config::{self, Config};
use base64::Engine;
use reqwest::blocking::{Client, multipart};
use serde::Deserialize;
use std::env;
use std::error::Error;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

const OPENAI_BASE_URL: &str = "https://api.openai.com/v1";
const GROQ_BASE_URL: &str = "https://api.groq.com/openai/v1";
const GEMINI_BASE_URL: &str = "https://generativelanguage.googleapis.com";
const GEMINI_INLINE_AUDIO_LIMIT: usize = 14 * 1024 * 1024;
const GEMINI_MULTIMODAL_MODEL: &str = "gemini-3.5-flash-lite";

#[derive(Clone, Debug, Default)]
pub struct TranscriptionOptions {
    pub mode: Option<String>,
    pub diarize: bool,
    pub timestamps: bool,
    pub translate_to: Option<String>,
    pub custom_vocabulary: Vec<String>,
    pub prompt: Option<String>,
}

#[derive(Debug)]
pub struct OpenAiCompatibleTranscriber {
    client: Client,
    provider: String,
    model: String,
    base_url: String,
    api_key: String,
}

#[derive(Deserialize)]
struct ApiResponse {
    #[serde(default)]
    text: String,
    error: Option<ApiError>,
}

#[derive(Deserialize)]
struct ApiError {
    message: String,
    #[serde(rename = "type")]
    kind: Option<String>,
}

impl OpenAiCompatibleTranscriber {
    pub fn from_config(config: &Config) -> Result<Self, Box<dyn Error>> {
        let provider = config.ai_provider.trim().to_ascii_lowercase();
        let model = if config.ai_model.trim().is_empty() {
            config::default_model_for_provider(&provider).to_owned()
        } else {
            config.ai_model.trim().to_owned()
        };
        let api_key = resolve_api_key(&provider, config.api_key.as_deref(), |name| {
            env::var(name).ok()
        })?;
        let default_base =
            match provider.as_str() {
                "openai" => OPENAI_BASE_URL,
                "groq" => GROQ_BASE_URL,
                other => return Err(format!(
                    "Rust headless transcription currently supports OpenAI and Groq, not {other:?}"
                )
                .into()),
            };
        Self::new(
            provider,
            model,
            config.ai_base_url.as_deref().unwrap_or(default_base),
            api_key,
        )
    }

    fn new(
        provider: String,
        model: String,
        base_url: &str,
        api_key: String,
    ) -> Result<Self, Box<dyn Error>> {
        let client = Client::builder()
            .timeout(Duration::from_secs(180))
            .build()?;
        Ok(Self {
            client,
            provider,
            model,
            base_url: base_url.trim_end_matches('/').to_owned(),
            api_key,
        })
    }

    pub fn transcribe_file(
        &self,
        path: &Path,
        prompt: Option<&str>,
    ) -> Result<String, Box<dyn Error>> {
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let (mime, suffix) = match extension.as_str() {
            "wav" => ("audio/wav", "wav"),
            "mp3" => ("audio/mpeg", "mp3"),
            "flac" => ("audio/flac", "flac"),
            "ogg" | "oga" => ("audio/ogg", "ogg"),
            "m4a" | "mp4" => ("audio/mp4", "m4a"),
            "webm" => ("audio/webm", "webm"),
            "aac" => ("audio/aac", "aac"),
            _ => return Err(format!("unsupported audio extension: .{extension}").into()),
        };
        let bytes = fs::read(path)?;
        self.transcribe_bytes(&bytes, mime, suffix, prompt)
    }

    fn transcribe_bytes(
        &self,
        bytes: &[u8],
        mime: &str,
        extension: &str,
        prompt: Option<&str>,
    ) -> Result<String, Box<dyn Error>> {
        if bytes.is_empty() {
            return Err("cannot transcribe an empty audio file".into());
        }
        let filename = format!("audio.{extension}");
        let part = multipart::Part::bytes(bytes.to_vec())
            .file_name(filename)
            .mime_str(mime)?;
        let mut form = multipart::Form::new()
            .part("file", part)
            .text("model", self.model.clone());
        if let Some(prompt) = prompt.map(str::trim).filter(|value| !value.is_empty()) {
            form = form.text("prompt", prompt.to_owned());
        }
        let url = format!("{}/audio/transcriptions", self.base_url);
        let response = self
            .client
            .post(url)
            .bearer_auth(&self.api_key)
            .multipart(form)
            .send()?;
        let status = response.status();
        let payload = response.text()?;
        let parsed: ApiResponse = serde_json::from_str(&payload).map_err(|error| {
            format!(
                "{} transcription API returned invalid JSON (HTTP {status}): {error}",
                self.provider
            )
        })?;
        if let Some(error) = parsed.error {
            let kind = error.kind.unwrap_or_else(|| "unknown".into());
            return Err(format!("{} API error ({kind}): {}", self.provider, error.message).into());
        }
        if !status.is_success() {
            return Err(format!("{} API HTTP {status}: {}", self.provider, payload.trim()).into());
        }
        let text = parsed.text.trim();
        if text.is_empty() {
            return Err(format!("{} returned an empty transcription", self.provider).into());
        }
        Ok(text.to_owned())
    }
}

#[derive(Debug)]
pub struct GeminiTranscriber {
    client: Client,
    model: String,
    base_url: String,
    api_key: String,
}

#[derive(Deserialize)]
struct GeminiResponse {
    #[serde(default)]
    candidates: Vec<GeminiCandidate>,
    error: Option<GeminiError>,
}

#[derive(Deserialize)]
struct GeminiCandidate {
    content: GeminiContent,
    #[serde(rename = "finishReason", default)]
    finish_reason: String,
}

#[derive(Deserialize)]
struct GeminiContent {
    #[serde(default)]
    parts: Vec<GeminiPart>,
}

#[derive(Deserialize)]
struct GeminiPart {
    #[serde(default)]
    text: String,
    #[serde(rename = "audioTranscription")]
    audio_transcription: Option<GeminiAudioTranscription>,
}

#[derive(Deserialize)]
struct GeminiFileUploadResponse {
    file: Option<GeminiUploadedFile>,
    error: Option<GeminiError>,
}

#[derive(Deserialize)]
struct GeminiUploadedFile {
    uri: String,
    name: String,
}

#[derive(Deserialize)]
struct GeminiAudioTranscription {
    text: String,
    #[serde(rename = "speakerLabel", default)]
    speaker_label: String,
}

#[derive(Deserialize)]
struct GeminiError {
    code: u16,
    message: String,
    status: String,
}

impl GeminiTranscriber {
    pub fn from_config(config: &Config) -> Result<Self, Box<dyn Error>> {
        let api_key = resolve_api_key("gemini", config.api_key.as_deref(), |name| {
            env::var(name).ok()
        })?;
        let model = if config.ai_model.trim().is_empty() {
            "gemini-transcribe-1"
        } else {
            config.ai_model.trim()
        };
        let base = config
            .ai_base_url
            .as_deref()
            .filter(|url| !url.trim().is_empty())
            .unwrap_or(GEMINI_BASE_URL);
        let client = Client::builder()
            .timeout(Duration::from_secs(180))
            .build()?;
        Ok(Self {
            client,
            model: model.to_owned(),
            base_url: base.trim_end_matches('/').to_owned(),
            api_key,
        })
    }

    #[cfg(test)]
    fn new(model: &str, base_url: &str, api_key: &str) -> Result<Self, Box<dyn Error>> {
        let client = Client::builder()
            .timeout(Duration::from_secs(180))
            .build()?;
        Ok(Self {
            client,
            model: model.to_owned(),
            base_url: base_url.trim_end_matches('/').to_owned(),
            api_key: api_key.to_owned(),
        })
    }

    pub fn transcribe_file(
        &self,
        path: &Path,
        prompt: Option<&str>,
    ) -> Result<String, Box<dyn Error>> {
        self.transcribe_file_with_options(
            path,
            &TranscriptionOptions {
                mode: Some("smart".into()),
                prompt: prompt.map(str::to_owned),
                ..TranscriptionOptions::default()
            },
            10,
        )
    }

    fn process_text(&self, action: &str, transcript: &str) -> Result<String, Box<dyn Error>> {
        if !self.model.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '.' | '_')
        }) {
            return Err("Gemini model name contains unsupported path characters".into());
        }
        let (instruction, model) = match action {
            "summarize" => (
                "Summarize this transcript. Keep the summary concise, include key points and action items when present, and do not add facts that are not in the transcript.",
                self.model.as_str(),
            ),
            "polish" => (
                "Clean up punctuation, capitalization, paragraph breaks, and obvious speech-recognition artifacts. Preserve the original meaning, speaker labels, and timestamps. Return only the revised transcript.",
                self.model.as_str(),
            ),
            _ => return Err(format!("unsupported transcript action: {action}").into()),
        };
        let model = if model.to_ascii_lowercase().contains("transcribe") {
            GEMINI_MULTIMODAL_MODEL
        } else {
            model
        };
        let url = format!("{}/v1beta/models/{model}:generateContent", self.base_url);
        let response = self.client.post(url)
            .header("x-goog-api-key", &self.api_key)
            .json(&serde_json::json!({"contents":[{"parts":[{"text":format!("{instruction}\n\nTranscript:\n{transcript}")}]}]}))
            .send()?;
        let status = response.status();
        let payload = response.text()?;
        let parsed: GeminiResponse = serde_json::from_str(&payload)
            .map_err(|error| format!("Gemini returned invalid JSON (HTTP {status}): {error}"))?;
        if let Some(error) = parsed.error {
            return Err(format!(
                "Gemini API error ({} {}): {}",
                error.code, error.status, error.message
            )
            .into());
        }
        if !status.is_success() {
            return Err(format!("Gemini API HTTP {status}: {}", payload.trim()).into());
        }
        let text = parsed
            .candidates
            .first()
            .map(|candidate| {
                candidate
                    .content
                    .parts
                    .iter()
                    .map(|part| part.text.as_str())
                    .collect::<String>()
            })
            .unwrap_or_default();
        if text.trim().is_empty() {
            return Err("Gemini returned empty text".into());
        }
        Ok(text.trim().to_owned())
    }

    pub fn transcribe_file_with_options(
        &self,
        path: &Path,
        options: &TranscriptionOptions,
        batch_minutes: u8,
    ) -> Result<String, Box<dyn Error>> {
        self.transcribe_file_with_options_progress(path, options, batch_minutes, |_, _| {})
    }

    pub fn transcribe_file_with_options_progress(
        &self,
        path: &Path,
        options: &TranscriptionOptions,
        batch_minutes: u8,
        mut progress: impl FnMut(usize, usize),
    ) -> Result<String, Box<dyn Error>> {
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let mime = match extension.as_str() {
            "wav" => "audio/wav",
            "mp3" => "audio/mpeg",
            "flac" => "audio/flac",
            "ogg" | "oga" => "audio/ogg",
            "m4a" | "mp4" => "audio/mp4",
            "webm" => "audio/webm",
            "aac" => "audio/aac",
            _ => return Err(format!("unsupported audio extension: .{extension}").into()),
        };
        let bytes = fs::read(path)?;
        if bytes.is_empty() {
            return Err("cannot transcribe an empty audio file".into());
        }
        let mut chunks = split_wav_batches(&bytes, mime, batch_minutes)?;
        if extension != "wav" && chunks.len() == 1 {
            if let Ok(split) = split_non_wav_with_ffmpeg(path, batch_minutes) {
                if split.len() > 1 {
                    chunks = split;
                }
            }
        }
        let total_batches = chunks.len();
        let mut transcripts = Vec::new();
        for (index, chunk) in chunks.iter().enumerate() {
            progress(index + 1, total_batches);
            let mut transcript =
                self.transcribe_bytes_with_options(&chunk.bytes, &chunk.mime, options)?;
            if options.timestamps && !transcript.is_empty() && !chunk.offset.is_zero() {
                transcript = shift_timestamps(&transcript, chunk.offset);
            }
            if !transcript.trim().is_empty() {
                transcripts.push(transcript.trim().to_owned());
            }
        }
        if transcripts.is_empty() {
            return Err("no speech detected in audio".into());
        }
        Ok(transcripts.join("\n\n"))
    }

    #[cfg(test)]
    fn transcribe_bytes(
        &self,
        bytes: &[u8],
        mime: &str,
        prompt: Option<&str>,
    ) -> Result<String, Box<dyn Error>> {
        self.transcribe_bytes_with_options(
            bytes,
            mime,
            &TranscriptionOptions {
                mode: Some("smart".into()),
                prompt: prompt.map(str::to_owned),
                ..TranscriptionOptions::default()
            },
        )
    }

    fn transcribe_bytes_with_options(
        &self,
        bytes: &[u8],
        mime: &str,
        options: &TranscriptionOptions,
    ) -> Result<String, Box<dyn Error>> {
        if bytes.is_empty() {
            return Err("cannot transcribe an empty audio file".into());
        }
        if !self.model.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '.' | '_')
        }) {
            return Err("Gemini model name contains unsupported path characters".into());
        }
        let (audio_part, uploaded_file_name) = if bytes.len() > GEMINI_INLINE_AUDIO_LIMIT {
            let file = self.upload_file(bytes, mime)?;
            (
                serde_json::json!({"fileData":{"mimeType":mime,"fileUri":file.uri}}),
                Some(file.name),
            )
        } else {
            (
                serde_json::json!({"inlineData":{"mimeType":mime,"data":base64::engine::general_purpose::STANDARD.encode(bytes)}}),
                None,
            )
        };
        let prompt = options
            .prompt
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let needs_multimodal = options.timestamps
            || options
                .translate_to
                .as_deref()
                .is_some_and(|value| !value.trim().is_empty())
            || prompt.is_some();
        let mut target_model = self.model.as_str();
        let dedicated = self.model.to_ascii_lowercase().contains("transcribe") && !needs_multimodal;
        let mut parts = Vec::new();
        let mut request = serde_json::json!({});
        if dedicated {
            let mode = if options
                .mode
                .as_deref()
                .is_some_and(|mode| mode.eq_ignore_ascii_case("verbatim"))
                || options.diarize
            {
                "VERBATIM"
            } else {
                "SMART"
            };
            let mut transcription = serde_json::json!({"mode":mode});
            if options.diarize {
                transcription["diarization"] = serde_json::json!(true);
            }
            if !options.custom_vocabulary.is_empty() {
                transcription["customVocabulary"] = serde_json::json!(options.custom_vocabulary);
            }
            request["generationConfig"] =
                serde_json::json!({"audioTranscriptionConfig":transcription});
        } else {
            if self.model.to_ascii_lowercase().contains("transcribe") {
                target_model = GEMINI_MULTIMODAL_MODEL;
            }
            parts.push(serde_json::json!({"text":build_prompt(options)}));
        }
        parts.push(audio_part);
        request["contents"] = serde_json::json!([{"parts":parts}]);
        let url = format!(
            "{}/v1beta/models/{target_model}:generateContent",
            self.base_url
        );
        let result = (|| -> Result<String, Box<dyn Error>> {
            let response = self
                .client
                .post(url)
                .header("x-goog-api-key", &self.api_key)
                .json(&request)
                .send()?;
            let status = response.status();
            let payload = response.text()?;
            let parsed: GeminiResponse = serde_json::from_str(&payload).map_err(|error| {
                format!("Gemini returned invalid JSON (HTTP {status}): {error}")
            })?;
            if let Some(error) = parsed.error {
                return Err(format!(
                    "Gemini API error ({} {}): {}",
                    error.code, error.status, error.message
                )
                .into());
            }
            if !status.is_success() {
                return Err(format!("Gemini API HTTP {status}: {}", payload.trim()).into());
            }
            let candidate = parsed
                .candidates
                .first()
                .ok_or("Gemini returned no candidates")?;
            let transcript = extract_gemini_transcript(&candidate.content.parts, options.diarize);
            if transcript.trim().is_empty()
                && !candidate.finish_reason.is_empty()
                && candidate.finish_reason != "STOP"
            {
                return Err(format!(
                    "Gemini returned an empty transcription (finishReason={})",
                    candidate.finish_reason
                )
                .into());
            }
            Ok(transcript.trim().to_owned())
        })();
        if let Some(file_name) = uploaded_file_name {
            let _ = self.delete_file(&file_name);
        }
        result
    }

    fn upload_file(&self, bytes: &[u8], mime: &str) -> Result<GeminiUploadedFile, Box<dyn Error>> {
        let start_url = format!("{}/upload/v1beta/files", self.base_url);
        let start = self
            .client
            .post(start_url)
            .header("x-goog-api-key", &self.api_key)
            .header("X-Goog-Upload-Protocol", "resumable")
            .header("X-Goog-Upload-Command", "start")
            .header("X-Goog-Upload-Header-Content-Length", bytes.len())
            .header("X-Goog-Upload-Header-Content-Type", mime)
            .json(&serde_json::json!({"file":{"display_name":"echomind-recording"}}))
            .send()?;
        let status = start.status();
        let upload_url = start
            .headers()
            .get("x-goog-upload-url")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let start_body = start.text()?;
        if !status.is_success() {
            return Err(format!(
                "Gemini file upload start failed (HTTP {status}): {}",
                start_body.trim()
            )
            .into());
        }
        let upload_url =
            upload_url.ok_or("Gemini file upload response omitted X-Goog-Upload-URL")?;
        let upload = self
            .client
            .post(upload_url)
            .header("X-Goog-Upload-Offset", "0")
            .header("X-Goog-Upload-Command", "upload, finalize")
            .header("Content-Type", mime)
            .body(bytes.to_vec())
            .send()?;
        let status = upload.status();
        let body = upload.text()?;
        let parsed: GeminiFileUploadResponse = serde_json::from_str(&body).map_err(|error| {
            format!("Gemini file upload returned invalid JSON (HTTP {status}): {error}")
        })?;
        if let Some(error) = parsed.error {
            return Err(format!(
                "Gemini file upload API error ({}): {}",
                error.code, error.message
            )
            .into());
        }
        if !status.is_success() {
            return Err(
                format!("Gemini file upload failed (HTTP {status}): {}", body.trim()).into(),
            );
        }
        let file = parsed
            .file
            .ok_or("Gemini file upload response omitted file metadata")?;
        if file.uri.trim().is_empty() || file.name.trim().is_empty() {
            return Err("Gemini file upload returned empty file metadata".into());
        }
        Ok(file)
    }

    fn delete_file(&self, name: &str) -> Result<(), Box<dyn Error>> {
        let resource = name.trim_start_matches('/');
        let url = format!("{}/v1beta/{resource}", self.base_url);
        let response = self
            .client
            .delete(url)
            .header("x-goog-api-key", &self.api_key)
            .send()?;
        if !response.status().is_success() {
            return Err(format!("Gemini file cleanup failed (HTTP {})", response.status()).into());
        }
        Ok(())
    }
}

pub fn transcribe_file(
    config: &Config,
    path: &Path,
    prompt: Option<&str>,
) -> Result<String, Box<dyn Error>> {
    transcribe_file_with_progress(config, path, prompt, |_, _| {})
}

pub fn transcribe_file_with_progress(
    config: &Config,
    path: &Path,
    prompt: Option<&str>,
    mut progress: impl FnMut(usize, usize),
) -> Result<String, Box<dyn Error>> {
    transcribe_file_with_options_progress(
        config,
        path,
        &TranscriptionOptions {
            mode: config.transcription_mode.clone(),
            diarize: config.speaker_diarization,
            timestamps: config.include_timestamps,
            translate_to: config.translate_to.clone(),
            custom_vocabulary: config
                .custom_vocabulary
                .as_deref()
                .map(config::parse_vocabulary)
                .unwrap_or_default(),
            prompt: prompt.map(str::to_owned),
        },
        config.batch_minutes.unwrap_or(10),
        &mut progress,
    )
}

pub fn transcribe_file_with_options(
    config: &Config,
    path: &Path,
    options: &TranscriptionOptions,
    batch_minutes: u8,
) -> Result<String, Box<dyn Error>> {
    transcribe_file_with_options_progress(config, path, options, batch_minutes, |_, _| {})
}

pub fn transcribe_file_with_options_progress(
    config: &Config,
    path: &Path,
    options: &TranscriptionOptions,
    batch_minutes: u8,
    mut progress: impl FnMut(usize, usize),
) -> Result<String, Box<dyn Error>> {
    match config.ai_provider.trim().to_ascii_lowercase().as_str() {
        "openai" | "groq" => {
            if options
                .mode
                .as_deref()
                .is_some_and(|mode| !mode.eq_ignore_ascii_case("smart"))
            {
                return Err("verbatim mode is currently supported only by Gemini".into());
            }
            if options.diarize
                || options.timestamps
                || options
                    .translate_to
                    .as_deref()
                    .is_some_and(|value| !value.trim().is_empty())
            {
                return Err("speaker diarization, timestamps, and translation are currently supported only by Gemini".into());
            }
            if batch_minutes != 10 {
                return Err("custom batch lengths are currently supported only by Gemini".into());
            }
            let prompt = if options.custom_vocabulary.is_empty() {
                options.prompt.clone()
            } else {
                Some(format!(
                    "Use these spelling hints when appropriate: {}. {}",
                    options.custom_vocabulary.join(", "),
                    options.prompt.as_deref().unwrap_or_default()
                ))
            };
            progress(1, 1);
            OpenAiCompatibleTranscriber::from_config(config)?
                .transcribe_file(path, prompt.as_deref())
        }
        "gemini" | "google" | "" => GeminiTranscriber::from_config(config)?
            .transcribe_file_with_options_progress(path, options, batch_minutes, &mut progress),
        provider => Err(format!(
            "unsupported AI provider {provider:?} (supported: gemini, openai, groq)"
        )
        .into()),
    }
}

/// Ask Gemini to summarize or polish a transcript using the configured API key and model.
pub fn process_transcript(
    config: &Config,
    action: &str,
    transcript: &str,
) -> Result<String, Box<dyn Error>> {
    match config.ai_provider.trim().to_ascii_lowercase().as_str() {
        "gemini" | "google" | "" => GeminiTranscriber::from_config(config)?.process_text(action, transcript),
        provider => Err(format!("transcript {action} is currently supported with Gemini only (configured provider: {provider})").into()),
    }
}

struct AudioChunk {
    bytes: Vec<u8>,
    mime: String,
    offset: Duration,
}

struct WavLayout {
    data_header: usize,
    data_start: usize,
    data_end: usize,
    sample_rate: u32,
    block_align: usize,
}

fn split_wav_batches(
    bytes: &[u8],
    mime: &str,
    batch_minutes: u8,
) -> Result<Vec<AudioChunk>, Box<dyn Error>> {
    let Some(wav) = parse_pcm_wav(bytes)? else {
        return Ok(vec![AudioChunk {
            bytes: bytes.to_vec(),
            mime: mime.to_owned(),
            offset: Duration::ZERO,
        }]);
    };
    let WavLayout {
        data_header,
        data_start,
        data_end,
        sample_rate,
        block_align,
    } = wav;
    let max_seconds = u64::from(if batch_minutes == 0 {
        10
    } else {
        batch_minutes.min(15)
    }) * 60;
    let data_len = data_end - data_start;
    if block_align == 0 || data_len % block_align != 0 {
        return Err("WAV audio data is not aligned to complete sample frames".into());
    }
    let frames = data_len / block_align;
    let duration = frames as f64 / f64::from(sample_rate);
    if duration <= max_seconds as f64 || frames == 0 {
        return Ok(vec![AudioChunk {
            bytes: bytes.to_vec(),
            mime: mime.to_owned(),
            offset: Duration::ZERO,
        }]);
    }
    let frames_per_batch = usize::try_from(
        max_seconds
            .checked_mul(u64::from(sample_rate))
            .ok_or("WAV batch size overflow")?,
    )
    .map_err(|_| "WAV batch size overflow")?;
    let num_batches = frames.div_ceil(frames_per_batch);
    let balanced_frames = frames.div_ceil(num_batches);
    let mut chunks = Vec::with_capacity(num_batches);
    let mut start_frame = 0;
    while start_frame < frames {
        let end_frame = (start_frame + balanced_frames).min(frames);
        let from = data_start + start_frame * block_align;
        let to = data_start + end_frame * block_align;
        let mut chunk = Vec::with_capacity(data_header + to - from);
        chunk.extend_from_slice(&bytes[..data_start]);
        chunk.extend_from_slice(&bytes[from..to]);
        let data_size =
            u32::try_from(to - from).map_err(|_| "WAV batch exceeds RIFF size limit")?;
        let riff_size = u32::try_from(chunk.len().saturating_sub(8))
            .map_err(|_| "WAV batch exceeds RIFF size limit")?;
        chunk[4..8].copy_from_slice(&riff_size.to_le_bytes());
        // The parser returns data header start, whose size field is four bytes before data_start.
        chunk[data_header + 4..data_header + 8].copy_from_slice(&data_size.to_le_bytes());
        let offset = Duration::from_secs_f64(start_frame as f64 / f64::from(sample_rate));
        chunks.push(AudioChunk {
            bytes: chunk,
            mime: "audio/wav".into(),
            offset,
        });
        start_frame = end_frame;
    }
    Ok(chunks)
}

fn split_non_wav_with_ffmpeg(
    path: &Path,
    batch_minutes: u8,
) -> Result<Vec<AudioChunk>, Box<dyn Error>> {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let directory =
        std::env::temp_dir().join(format!("echomind-batches-{}-{nonce}", std::process::id()));
    fs::create_dir(&directory)?;
    let pattern = directory.join("chunk_%04d.wav");
    let seconds = u64::from(if batch_minutes == 0 {
        10
    } else {
        batch_minutes.min(15)
    }) * 60;
    let result = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(path)
        .args(["-f", "segment", "-segment_time"])
        .arg(seconds.to_string())
        .args(["-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le"])
        .arg(pattern)
        .output();
    let chunks_result = (|| -> Result<Vec<AudioChunk>, Box<dyn Error>> {
        let output = result?;
        if !output.status.success() {
            return Err(format!(
                "ffmpeg could not split audio: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )
            .into());
        }
        let mut paths = fs::read_dir(&directory)?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|file| file.extension().is_some_and(|ext| ext == "wav"))
            .collect::<Vec<_>>();
        paths.sort();
        if paths.len() < 2 {
            return Ok(Vec::new());
        }
        let mut chunks = Vec::with_capacity(paths.len());
        let mut offset = Duration::ZERO;
        for file in paths {
            let bytes = fs::read(file)?;
            let duration = parse_pcm_wav(&bytes)?
                .map(|layout| {
                    let frames = (layout.data_end - layout.data_start) / layout.block_align;
                    Duration::from_secs_f64(frames as f64 / f64::from(layout.sample_rate))
                })
                .unwrap_or_default();
            chunks.push(AudioChunk {
                bytes,
                mime: "audio/wav".into(),
                offset,
            });
            offset += duration;
        }
        Ok(chunks)
    })();
    let _ = fs::remove_dir_all(directory);
    chunks_result
}

fn parse_pcm_wav(bytes: &[u8]) -> Result<Option<WavLayout>, Box<dyn Error>> {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Ok(None);
    }
    let mut cursor: usize = 12;
    let mut format = None;
    let mut data = None;
    while cursor.checked_add(8).is_some_and(|end| end <= bytes.len()) {
        let tag = &bytes[cursor..cursor + 4];
        let len = u32::from_le_bytes(bytes[cursor + 4..cursor + 8].try_into()?) as usize;
        let start = cursor + 8;
        let end = start.checked_add(len).ok_or("invalid WAV chunk length")?;
        if end > bytes.len() {
            return Err("WAV chunk extends beyond file bounds".into());
        }
        if tag == b"fmt " && len >= 16 {
            let encoding = u16::from_le_bytes(bytes[start..start + 2].try_into()?);
            let channels = u16::from_le_bytes(bytes[start + 2..start + 4].try_into()?);
            let sample_rate = u32::from_le_bytes(bytes[start + 4..start + 8].try_into()?);
            let block_align =
                u16::from_le_bytes(bytes[start + 12..start + 14].try_into()?) as usize;
            if encoding != 1 || channels == 0 || sample_rate == 0 || block_align == 0 {
                return Ok(None);
            }
            format = Some((sample_rate, block_align));
        } else if tag == b"data" {
            data = Some((cursor, start, end));
            break;
        }
        cursor = end + (len & 1);
    }
    let Some((sample_rate, block_align)) = format else {
        return Ok(None);
    };
    let Some((header, start, end)) = data else {
        return Err("WAV file has no data chunk".into());
    };
    Ok(Some(WavLayout {
        data_header: header,
        data_start: start,
        data_end: end,
        sample_rate,
        block_align,
    }))
}

fn build_prompt(options: &TranscriptionOptions) -> String {
    let mut sentences = Vec::new();
    if let Some(language) = options
        .translate_to
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        sentences.push(format!(
            "Transcribe the spoken audio accurately and translate it into {language}."
        ));
    } else if options
        .mode
        .as_deref()
        .is_some_and(|mode| mode.eq_ignore_ascii_case("verbatim"))
    {
        sentences.push(
            "Transcribe the speech verbatim, preserving exact phrasing and filler words.".into(),
        );
    } else {
        sentences.push(
            "Transcribe the speech accurately with natural punctuation and paragraph breaks."
                .into(),
        );
    }
    if options.diarize {
        sentences.push(
            "Identify speakers and label each turn as Speaker 1, Speaker 2, and so on.".into(),
        );
    }
    if options.timestamps {
        sentences.push(
            "Prefix segments with timestamps in [MM:SS] format, or [HH:MM:SS] after one hour."
                .into(),
        );
    }
    if !options.custom_vocabulary.is_empty() {
        sentences.push(format!(
            "Use these spelling hints when appropriate: {}.",
            options.custom_vocabulary.join(", ")
        ));
    }
    if let Some(prompt) = options
        .prompt
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        sentences.push(format!("Additional instructions: {prompt}"));
    }
    sentences.push("Return only the transcript text without a preamble or markdown.".into());
    sentences.join(" ")
}

fn extract_gemini_transcript(parts: &[GeminiPart], diarize: bool) -> String {
    let mut plain = Vec::new();
    let mut turns: Vec<(String, Vec<String>)> = Vec::new();
    for part in parts {
        let text = if !part.text.trim().is_empty() {
            part.text.trim()
        } else if let Some(audio) = &part.audio_transcription {
            audio.text.trim()
        } else {
            ""
        };
        if text.is_empty() {
            continue;
        }
        let speaker = if diarize {
            part.audio_transcription
                .as_ref()
                .and_then(|audio| format_speaker(&audio.speaker_label))
                .filter(|label| !label.is_empty())
        } else {
            None
        };
        if let Some(speaker) = speaker {
            if turns.last().is_some_and(|(prior, _)| prior == &speaker) {
                turns.last_mut().unwrap().1.push(text.into());
            } else {
                turns.push((speaker, vec![text.into()]));
            }
        } else {
            plain.push(text.to_owned());
        }
    }
    if !turns.is_empty() {
        return turns
            .into_iter()
            .map(|(speaker, text)| format!("{speaker}: {}", text.join(" ")))
            .collect::<Vec<_>>()
            .join("\n");
    }
    plain.join(" ")
}

fn format_speaker(label: &str) -> Option<String> {
    let label = label.trim();
    if label.is_empty() {
        return None;
    }
    if let Some(index) = label
        .strip_prefix("spk:")
        .and_then(|n| n.parse::<u32>().ok())
    {
        return Some(format!("Speaker {}", index + 1));
    }
    Some(label.to_owned())
}

fn shift_timestamps(text: &str, offset: Duration) -> String {
    let offset = offset.as_secs();
    let chars: Vec<char> = text.chars().collect();
    let mut result = String::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '[' {
            if let Some(end) = chars[index..]
                .iter()
                .position(|ch| *ch == ']')
                .map(|n| index + n)
            {
                let stamp: String = chars[index + 1..end].iter().collect();
                let nums = stamp
                    .split(':')
                    .map(str::parse::<u64>)
                    .collect::<Result<Vec<_>, _>>();
                if let Ok(nums) = nums {
                    let total = match nums.as_slice() {
                        [m, s] if *s < 60 => Some(m * 60 + s + offset),
                        [h, m, s] if *m < 60 && *s < 60 => Some(h * 3600 + m * 60 + s + offset),
                        _ => None,
                    };
                    if let Some(total) = total {
                        if total >= 3600 {
                            result.push_str(&format!(
                                "[{:02}:{:02}:{:02}]",
                                total / 3600,
                                total / 60 % 60,
                                total % 60
                            ));
                        } else {
                            result.push_str(&format!("[{:02}:{:02}]", total / 60, total % 60));
                        }
                        index = end + 1;
                        continue;
                    }
                }
            }
        }
        result.push(chars[index]);
        index += 1;
    }
    result
}

pub fn resolve_api_key(
    provider: &str,
    configured_key: Option<&str>,
    mut lookup: impl FnMut(&str) -> Option<String>,
) -> Result<String, String> {
    if let Some(key) = configured_key.map(str::trim).filter(|key| !key.is_empty()) {
        return Ok(key.to_owned());
    }
    let names: &[&str] = match provider.trim().to_ascii_lowercase().as_str() {
        "openai" => &["OPENAI_API_KEY", "ECHOMIND_API_KEY"],
        "groq" => &["GROQ_API_KEY", "ECHOMIND_API_KEY"],
        "gemini" | "google" | "" => &["GEMINI_API_KEY", "GOOGLE_API_KEY", "ECHOMIND_API_KEY"],
        _ => &["ECHOMIND_API_KEY"],
    };
    for name in names {
        if let Some(key) = lookup(name)
            .map(|key| key.trim().to_owned())
            .filter(|key| !key.is_empty())
        {
            return Ok(key);
        }
    }
    Err(format!(
        "missing API key for {provider}: set {} or configure api_key in 'echomind config'",
        names.join(" / ")
    ))
}

#[cfg(test)]
mod tests {
    use super::{
        GeminiTranscriber, OpenAiCompatibleTranscriber, TranscriptionOptions,
        extract_gemini_transcript, resolve_api_key, shift_timestamps, split_wav_batches,
    };
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::thread;

    #[test]
    fn configured_key_takes_precedence_over_environment() {
        let key = resolve_api_key("openai", Some(" configured "), |_| {
            Some("environment".into())
        })
        .unwrap();
        assert_eq!(key, "configured");
    }

    #[test]
    fn provider_environment_fallback_is_ordered() {
        let key = resolve_api_key("groq", None, |name| match name {
            "GROQ_API_KEY" => Some("  ".into()),
            "ECHOMIND_API_KEY" => Some("shared".into()),
            _ => None,
        })
        .unwrap();
        assert_eq!(key, "shared");
    }

    #[test]
    fn gemini_environment_fallback_prefers_google_api_key_names() {
        let key = resolve_api_key("gemini", None, |name| match name {
            "GEMINI_API_KEY" => None,
            "GOOGLE_API_KEY" => Some("google-test-key".into()),
            "ECHOMIND_API_KEY" => Some("shared-test-key".into()),
            _ => None,
        })
        .unwrap();
        assert_eq!(key, "google-test-key");
    }

    #[test]
    fn missing_key_lists_supported_environment_names() {
        let error = resolve_api_key("openai", None, |_| None).unwrap_err();
        assert!(error.contains("OPENAI_API_KEY / ECHOMIND_API_KEY"));
    }

    fn mock_transcription_server(
        response_status: &str,
        response_body: &str,
    ) -> (String, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let status = response_status.to_owned();
        let body = response_body.to_owned();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buffer = [0_u8; 4096];
            let mut header_end = 0;
            loop {
                let count = stream.read(&mut buffer).unwrap();
                if count == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..count]);
                if let Some(pos) = request.windows(4).position(|part| part == b"\r\n\r\n") {
                    header_end = pos + 4;
                    break;
                }
            }
            let headers = String::from_utf8_lossy(&request[..header_end]);
            let content_length = headers
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().ok())
                        .flatten()
                })
                .unwrap_or(0);
            while request.len() < header_end + content_length {
                let count = stream.read(&mut buffer).unwrap();
                if count == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..count]);
            }
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).unwrap();
            String::from_utf8_lossy(&request).into_owned()
        });
        (format!("http://{address}/v1"), server)
    }

    #[test]
    fn sends_multipart_request_and_returns_transcript() {
        let (base, server) =
            mock_transcription_server("200 OK", r#"{"text":"  hello from mock  "}"#);
        let client = OpenAiCompatibleTranscriber::new(
            "openai".into(),
            "whisper-test".into(),
            &base,
            "secret-test-key".into(),
        )
        .unwrap();
        let text = client
            .transcribe_bytes(b"fake wav bytes", "audio/wav", "wav", Some("sample prompt"))
            .unwrap();
        let request = server.join().unwrap();
        assert_eq!(text, "hello from mock");
        assert!(request.starts_with("POST /v1/audio/transcriptions "));
        assert!(
            request
                .to_ascii_lowercase()
                .contains("authorization: bearer secret-test-key")
        );
        assert!(request.contains("name=\"model\""));
        assert!(request.contains("whisper-test"));
        assert!(request.contains("sample prompt"));
        assert!(request.contains("fake wav bytes"));
    }

    #[test]
    fn reports_provider_error_without_real_credentials() {
        let (base, server) = mock_transcription_server(
            "401 Unauthorized",
            r#"{"error":{"message":"invalid test key","type":"auth_error"}}"#,
        );
        let client = OpenAiCompatibleTranscriber::new(
            "openai".into(),
            "whisper-test".into(),
            &base,
            "bad-test-key".into(),
        )
        .unwrap();
        let error = client
            .transcribe_bytes(b"fake", "audio/wav", "wav", None)
            .unwrap_err()
            .to_string();
        let _request = server.join().unwrap();
        assert!(error.contains("auth_error"));
        assert!(error.contains("invalid test key"));
    }

    #[test]
    fn gemini_sends_audio_transcription_request_and_uses_api_key_header() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buffer = [0_u8; 4096];
            let mut header_end = 0;
            loop {
                let count = stream.read(&mut buffer).unwrap();
                if count == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..count]);
                if let Some(pos) = request.windows(4).position(|part| part == b"\r\n\r\n") {
                    header_end = pos + 4;
                    break;
                }
            }
            let headers = String::from_utf8_lossy(&request[..header_end]);
            let content_length = headers
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().ok())
                        .flatten()
                })
                .unwrap_or(0);
            while request.len() < header_end + content_length {
                let count = stream.read(&mut buffer).unwrap();
                if count == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..count]);
            }
            let body = r#"{"candidates":[{"content":{"parts":[{"text":"recognized words"}]},"finishReason":"STOP"}]}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).unwrap();
            String::from_utf8_lossy(&request).into_owned()
        });
        let base = format!("http://{address}");
        let client = GeminiTranscriber::new("gemini-transcribe-1", &base, "gemini-secret").unwrap();
        let text = client
            .transcribe_bytes(b"fake audio", "audio/wav", None)
            .unwrap();
        let request = server.join().unwrap();
        assert_eq!(text, "recognized words");
        assert!(request.starts_with("POST /v1beta/models/gemini-transcribe-1:generateContent "));
        assert!(
            request
                .to_ascii_lowercase()
                .contains("x-goog-api-key: gemini-secret")
        );
        assert!(request.contains("audioTranscriptionConfig"));
        assert!(request.contains("audio/wav"));
    }

    #[test]
    fn gemini_summarize_uses_text_generation_and_preserves_api_key_header() {
        let (base, server) = mock_transcription_server(
            "200 OK",
            r#"{"candidates":[{"content":{"parts":[{"text":"Key points: launch Friday."}]},"finishReason":"STOP"}]}"#,
        );
        let client = GeminiTranscriber::new("gemini-2.5-flash", &base, "gemini-test-key").unwrap();
        let result = client
            .process_text("summarize", "We will launch Friday.")
            .unwrap();
        let request = server.join().unwrap();
        assert_eq!(result, "Key points: launch Friday.");
        assert!(request.starts_with("POST /v1/v1beta/models/gemini-2.5-flash:generateContent "));
        assert!(
            request
                .to_ascii_lowercase()
                .contains("x-goog-api-key: gemini-test-key")
        );
        assert!(request.contains("Summarize this transcript"));
        assert!(request.contains("We will launch Friday."));
    }

    #[test]
    fn gemini_reads_audio_transcription_parts() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut input = [0_u8; 4096];
            let _ = stream.read(&mut input).unwrap();
            let body = r#"{"candidates":[{"content":{"parts":[{"audioTranscription":{"text":"spoken text","speakerLabel":"speaker_0","languageCode":"en-US"}}]},"finishReason":"STOP"}]}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).unwrap();
        });
        let client = GeminiTranscriber::new(
            "gemini-transcribe-1",
            &format!("http://{address}"),
            "test-key",
        )
        .unwrap();
        let text = client
            .transcribe_bytes(b"audio", "audio/wav", None)
            .unwrap();
        server.join().unwrap();
        assert_eq!(text, "spoken text");
    }

    #[test]
    fn gemini_dedicated_model_receives_mode_diarization_and_vocabulary() {
        let (base, server) = mock_transcription_server(
            "200 OK",
            r#"{"candidates":[{"content":{"parts":[{"text":"ok"}]},"finishReason":"STOP"}]}"#,
        );
        let client = GeminiTranscriber::new("gemini-transcribe-1", &base, "test-key").unwrap();
        let text = client
            .transcribe_bytes_with_options(
                b"audio",
                "audio/wav",
                &TranscriptionOptions {
                    mode: Some("verbatim".into()),
                    diarize: true,
                    custom_vocabulary: vec!["EchoMind".into()],
                    ..TranscriptionOptions::default()
                },
            )
            .unwrap();
        let request = server.join().unwrap();
        assert_eq!(text, "ok");
        assert!(request.contains("VERBATIM"));
        assert!(request.contains("diarization"));
        assert!(request.contains("customVocabulary"));
        assert!(request.contains("EchoMind"));
    }

    #[test]
    fn splits_pcm_wav_at_requested_duration_and_updates_headers() {
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&276_u32.to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&1_u32.to_le_bytes());
        wav.extend_from_slice(&2_u32.to_le_bytes());
        wav.extend_from_slice(&2_u16.to_le_bytes());
        wav.extend_from_slice(&16_u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&240_u32.to_le_bytes());
        wav.extend((0..120).flat_map(|sample| (sample as i16).to_le_bytes()));

        let chunks = split_wav_batches(&wav, "audio/wav", 1).unwrap();
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].offset.as_secs(), 0);
        assert_eq!(chunks[1].offset.as_secs(), 60);
        for chunk in chunks {
            assert_eq!(chunk.bytes.len(), 164);
            assert_eq!(
                u32::from_le_bytes(chunk.bytes[40..44].try_into().unwrap()),
                120
            );
            assert_eq!(
                u32::from_le_bytes(chunk.bytes[4..8].try_into().unwrap()),
                156
            );
        }
    }

    #[test]
    fn timestamps_shift_and_diarized_parts_keep_speaker_turns() {
        assert_eq!(
            shift_timestamps("[00:05] Hello", std::time::Duration::from_secs(3600)),
            "[01:00:05] Hello"
        );
        let parts: Vec<super::GeminiPart> = serde_json::from_str(
            r#"[
            {"text":"Hi","audioTranscription":{"text":"Hi","speakerLabel":"spk:0"}},
            {"text":"there","audioTranscription":{"text":"there","speakerLabel":"spk:0"}},
            {"text":"Hello","audioTranscription":{"text":"Hello","speakerLabel":"spk:1"}}
        ]"#,
        )
        .unwrap();
        assert_eq!(
            extract_gemini_transcript(&parts, true),
            "Speaker 1: Hi there\nSpeaker 2: Hello"
        );
    }

    fn read_request(stream: &mut TcpStream) -> Vec<u8> {
        let mut request = Vec::new();
        let mut buffer = [0_u8; 8192];
        let mut header_end = None;
        loop {
            let count = stream.read(&mut buffer).unwrap();
            if count == 0 {
                break;
            }
            request.extend_from_slice(&buffer[..count]);
            if let Some(pos) = request.windows(4).position(|part| part == b"\r\n\r\n") {
                header_end = Some(pos + 4);
                break;
            }
        }
        let Some(header_end) = header_end else {
            return request;
        };
        let headers = String::from_utf8_lossy(&request[..header_end]);
        let content_length = headers
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().ok())
                    .flatten()
            })
            .unwrap_or(0);
        while request.len() < header_end + content_length {
            let count = stream.read(&mut buffer).unwrap();
            if count == 0 {
                break;
            }
            request.extend_from_slice(&buffer[..count]);
        }
        request
    }

    #[test]
    fn files_api_resumable_upload_returns_uri_and_deletes_temporary_file() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let upload_url = format!("http://{address}/upload/finalize");
        let upload_url_header = upload_url.clone();
        let server = thread::spawn(move || {
            let (mut start_stream, _) = listener.accept().unwrap();
            let start_request = read_request(&mut start_stream);
            let start = String::from_utf8_lossy(&start_request);
            assert!(start.starts_with("POST /upload/v1beta/files "));
            assert!(
                start
                    .to_ascii_lowercase()
                    .contains("x-goog-upload-command: start")
            );
            assert!(
                start
                    .to_ascii_lowercase()
                    .contains("x-goog-api-key: test-key")
            );
            write!(start_stream, "HTTP/1.1 200 OK\r\nX-Goog-Upload-URL: {upload_url_header}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();

            let (mut upload_stream, _) = listener.accept().unwrap();
            let upload_request = read_request(&mut upload_stream);
            let upload = String::from_utf8_lossy(&upload_request);
            assert!(upload.starts_with("POST /upload/finalize "));
            assert!(
                upload
                    .to_ascii_lowercase()
                    .contains("x-goog-upload-command: upload, finalize")
            );
            assert!(upload.ends_with("payload"));
            let body = r#"{"file":{"uri":"https://files.example/123","name":"files/123"}}"#;
            write!(upload_stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();

            let (mut delete_stream, _) = listener.accept().unwrap();
            let delete_request = read_request(&mut delete_stream);
            let delete = String::from_utf8_lossy(&delete_request);
            assert!(delete.starts_with("DELETE /v1beta/files/123 "));
            assert!(
                delete
                    .to_ascii_lowercase()
                    .contains("x-goog-api-key: test-key")
            );
            write!(
                delete_stream,
                "HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
        });

        let client = GeminiTranscriber::new(
            "gemini-transcribe-1",
            &format!("http://{address}"),
            "test-key",
        )
        .unwrap();
        let file = client.upload_file(b"payload", "audio/wav").unwrap();
        assert_eq!(file.uri, "https://files.example/123");
        assert_eq!(file.name, "files/123");
        client.delete_file(&file.name).unwrap();
        server.join().unwrap();
    }
}
