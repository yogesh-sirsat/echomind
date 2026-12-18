use crate::config::{self, Config};
use reqwest::blocking::{Client, multipart};
use serde::Deserialize;
use std::env;
use std::error::Error;
use std::fs;
use std::path::Path;
use std::time::Duration;

const OPENAI_BASE_URL: &str = "https://api.openai.com/v1";
const GROQ_BASE_URL: &str = "https://api.groq.com/openai/v1";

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
    use super::{OpenAiCompatibleTranscriber, resolve_api_key};
    use std::io::{Read, Write};
    use std::net::TcpListener;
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
}
