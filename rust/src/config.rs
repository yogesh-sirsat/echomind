use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Config {
    pub default_format: String,
    pub default_directory: String,
    pub default_quality: String,
    pub waveform_orientation: String,
    pub ai_provider: String,
    pub ai_model: String,
    #[serde(default)]
    pub live_model: String,
    #[serde(default)]
    pub live_transcription_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcription_mode: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub speaker_diarization: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub include_timestamps: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translate_to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_vocabulary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch_minutes: Option<u8>,
}

fn is_false(value: &bool) -> bool {
    !value
}

impl Default for Config {
    fn default() -> Self {
        Self {
            default_format: "wav".into(),
            default_directory: home_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("Recordings")
                .to_string_lossy()
                .into_owned(),
            default_quality: "medium".into(),
            waveform_orientation: "horizontal".into(),
            ai_provider: "gemini".into(),
            ai_model: "gemini-transcribe-1".into(),
            live_model: "gemini-live-1".into(),
            live_transcription_enabled: false,
            api_key: None,
            ai_base_url: None,
            transcription_mode: Some("smart".into()),
            speaker_diarization: false,
            include_timestamps: false,
            translate_to: None,
            custom_vocabulary: None,
            batch_minutes: Some(10),
        }
    }
}

impl Config {
    /// Fill fields omitted by older Go config files with Go-compatible defaults.
    pub fn apply_defaults(&mut self) {
        let defaults = Self::default();
        if self.default_format.is_empty() {
            self.default_format = defaults.default_format;
        }
        if self.default_directory.is_empty() {
            self.default_directory = defaults.default_directory;
        }
        if self.default_quality.is_empty() {
            self.default_quality = defaults.default_quality;
        }
        if self.waveform_orientation.is_empty() {
            self.waveform_orientation = defaults.waveform_orientation;
        }
        if self.ai_provider.is_empty() {
            self.ai_provider = defaults.ai_provider;
        }
        if self.ai_model.is_empty() {
            self.ai_model = default_model_for_provider(&self.ai_provider).into();
        }
        if self.live_model.is_empty() {
            self.live_model = defaults.live_model;
        }
        if self.transcription_mode.as_deref() != Some("verbatim") {
            self.transcription_mode = Some("smart".into());
        }
        self.batch_minutes = Some(match self.batch_minutes.unwrap_or(10) {
            0 => 10,
            minutes => minutes.min(15),
        });
    }
}

pub fn default_model_for_provider(provider: &str) -> &'static str {
    match provider.trim().to_ascii_lowercase().as_str() {
        "openai" => "whisper-1",
        "groq" => "whisper-large-v3-turbo",
        _ => "gemini-transcribe-1",
    }
}

pub fn parse_vocabulary(raw: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    raw.split(',')
        .map(str::trim)
        .filter(|term| !term.is_empty() && seen.insert((*term).to_owned()))
        .map(str::to_owned)
        .collect()
}

pub fn config_dir() -> io::Result<PathBuf> {
    home_dir()
        .map(|home| home.join(".echomind"))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "could not determine home directory",
            )
        })
}

pub fn config_file() -> io::Result<PathBuf> {
    Ok(config_dir()?.join("config.json"))
}

pub fn history_file() -> io::Result<PathBuf> {
    Ok(config_dir()?.join("history.json"))
}

pub fn load_config(path: &Path) -> io::Result<Config> {
    let data = match fs::read(path) {
        Ok(data) => data,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Config::default()),
        Err(error) => return Err(error),
    };
    let mut config: Config = serde_json::from_slice(&data).map_err(invalid_data)?;
    config.apply_defaults();
    Ok(config)
}

pub fn save_config(path: &Path, mut config: Config) -> io::Result<()> {
    config.apply_defaults();
    config.default_directory = expand_path(&config.default_directory);
    write_json_atomically(path, &config)
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct HistoryEntry {
    pub timestamp: String,
    pub file_name: String,
    pub file_path: String,
    pub format: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript_path: Option<String>,
}

pub fn load_history(path: &Path) -> io::Result<Vec<HistoryEntry>> {
    let data = match fs::read(path) {
        Ok(data) => data,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    serde_json::from_slice(&data).map_err(invalid_data)
}

pub fn add_to_history(path: &Path, mut entry: HistoryEntry) -> io::Result<()> {
    if entry.r#type.as_deref().is_none_or(str::is_empty) {
        entry.r#type = Some("audio".into());
    }
    let mut entries = load_history(path)?;
    entries.insert(0, entry);
    write_json_atomically(path, &entries)
}

fn write_json_atomically<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let temp = path.with_extension("json.tmp");
    let data = serde_json::to_vec_pretty(value).map_err(invalid_data)?;
    fs::write(&temp, data)?;
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    Ok(())
}

fn invalid_data(error: serde_json::Error) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        env::var_os("USERPROFILE")
            .or_else(|| env::var_os("HOME"))
            .map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        env::var_os("HOME").map(PathBuf::from)
    }
}

pub fn expand_path(path: &str) -> String {
    if path == "~" {
        return home_dir()
            .unwrap_or_else(|| PathBuf::from(path))
            .to_string_lossy()
            .into_owned();
    }
    if let Some(rest) = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        if let Some(home) = home_dir() {
            return home.join(rest).to_string_lossy().into_owned();
        }
    }
    path.to_owned()
}

#[cfg(test)]
mod tests {
    use super::{
        Config, HistoryEntry, add_to_history, default_model_for_provider, load_config,
        load_history, parse_vocabulary, save_config,
    };
    use std::fs;

    #[test]
    fn loads_go_config_fixture_with_omitted_optional_fields() {
        let source = r#"{
            "default_format":"wav","default_directory":"C:\\Users\\me\\Recordings",
            "default_quality":"high","waveform_orientation":"vertical",
            "ai_provider":"openai","ai_model":"whisper-1","speaker_diarization":true
        }"#;
        let mut config: Config = serde_json::from_str(source).unwrap();
        config.apply_defaults();
        assert_eq!(config.ai_provider, "openai");
        assert_eq!(config.transcription_mode.as_deref(), Some("smart"));
        assert_eq!(config.batch_minutes, Some(10));
        assert!(config.speaker_diarization);
    }

    #[test]
    fn history_fixture_accepts_go_timestamp_and_optional_fields() {
        let source = r#"[{"timestamp":"2026-12-18T10:00:00Z","file_name":"note.wav","file_path":"/notes/note.wav","format":"wav"},{"timestamp":"2026-12-18T11:00:00Z","file_name":"note.md","file_path":"/notes/note.md","format":"md","type":"transcript","transcript_path":"/notes/note.md"}]"#;
        let entries: Vec<HistoryEntry> = serde_json::from_str(source).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].r#type, None);
        assert_eq!(entries[1].r#type.as_deref(), Some("transcript"));
    }

    #[test]
    fn missing_history_file_is_empty() {
        let path =
            std::env::temp_dir().join(format!("echomind-history-{}.json", std::process::id()));
        let _ = fs::remove_file(&path);
        assert!(load_history(&path).unwrap().is_empty());
    }

    #[test]
    fn provider_defaults_and_vocabulary_match_go_behavior() {
        assert_eq!(default_model_for_provider(" OpenAI "), "whisper-1");
        assert_eq!(default_model_for_provider("groq"), "whisper-large-v3-turbo");
        assert_eq!(
            parse_vocabulary(" Alpha, Beta,Alpha,, "),
            vec!["Alpha", "Beta"]
        );
    }

    #[test]
    fn config_round_trip_preserves_values_and_defaults() {
        let dir = std::env::temp_dir().join(format!("echomind-config-test-{}", std::process::id()));
        let path = dir.join("config.json");
        let config = Config {
            ai_provider: "groq".into(),
            ai_model: "whisper-large-v3-turbo".into(),
            api_key: Some("test-key".into()),
            ..Config::default()
        };
        save_config(&path, config.clone()).unwrap();
        let updated = Config {
            speaker_diarization: true,
            ..config
        };
        save_config(&path, updated.clone()).unwrap();
        let loaded = load_config(&path).unwrap();
        assert_eq!(loaded, updated);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn history_add_prepends_and_defaults_type_to_audio() {
        let dir =
            std::env::temp_dir().join(format!("echomind-history-test-{}", std::process::id()));
        let path = dir.join("history.json");
        let entry = HistoryEntry {
            timestamp: "2026-12-18T12:00:00Z".into(),
            file_name: "clip.wav".into(),
            file_path: "/recordings/clip.wav".into(),
            format: "wav".into(),
            r#type: None,
            transcript_path: None,
        };
        add_to_history(&path, entry).unwrap();
        let entries = load_history(&path).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].r#type.as_deref(), Some("audio"));
        fs::remove_dir_all(dir).unwrap();
    }
}
