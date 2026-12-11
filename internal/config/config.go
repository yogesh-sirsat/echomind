package config

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
)

type Config struct {
	DefaultFormat       string `json:"default_format"`
	DefaultDirectory    string `json:"default_directory"`
	DefaultQuality      string `json:"default_quality"`      // low, medium, high
	WaveformOrientation string `json:"waveform_orientation"` // vertical, horizontal
	AIProvider          string `json:"ai_provider"`          // gemini, openai, groq
	AIModel             string `json:"ai_model"`             // e.g., gemini-transcribe-1
	APIKey              string `json:"api_key,omitempty"`    // optional; falls back to env vars
	AIBaseURL           string `json:"ai_base_url,omitempty"`

	// AI transcription feature preferences
	TranscriptionMode  string `json:"transcription_mode,omitempty"`  // smart, verbatim
	SpeakerDiarization bool   `json:"speaker_diarization,omitempty"` // separate speakers (Speaker 1, Speaker 2, ...)
	IncludeTimestamps  bool   `json:"include_timestamps,omitempty"`  // include [MM:SS] timestamps
	TranslateTo        string `json:"translate_to,omitempty"`        // optional target language
	CustomVocabulary   string `json:"custom_vocabulary,omitempty"`   // comma-separated terms/names
	BatchMinutes       int    `json:"batch_minutes,omitempty"`       // auto-split long audio into N-min batches (default 10, max 15)
}

// DefaultConfig returns sensible cross-platform defaults.
func DefaultConfig() Config {
	home, _ := os.UserHomeDir()
	return Config{
		DefaultFormat:       "wav",
		DefaultDirectory:    filepath.Join(home, "Recordings"),
		DefaultQuality:      "medium",
		WaveformOrientation: "horizontal",
		AIProvider:          "gemini",
		AIModel:             "gemini-transcribe-1",
		TranscriptionMode:   "smart",
		BatchMinutes:        10,
	}
}

func applyDefaults(cfg *Config) {
	def := DefaultConfig()
	if cfg.DefaultFormat == "" {
		cfg.DefaultFormat = def.DefaultFormat
	}
	if cfg.DefaultDirectory == "" {
		cfg.DefaultDirectory = def.DefaultDirectory
	}
	if cfg.DefaultQuality == "" {
		cfg.DefaultQuality = def.DefaultQuality
	}
	if cfg.WaveformOrientation == "" {
		cfg.WaveformOrientation = def.WaveformOrientation
	}
	if cfg.AIProvider == "" {
		cfg.AIProvider = def.AIProvider
	}
	if cfg.AIModel == "" {
		cfg.AIModel = DefaultModelForProvider(cfg.AIProvider)
	}
	if cfg.TranscriptionMode != "verbatim" {
		cfg.TranscriptionMode = "smart"
	}
	if cfg.BatchMinutes <= 0 {
		cfg.BatchMinutes = def.BatchMinutes
	} else if cfg.BatchMinutes > 15 {
		cfg.BatchMinutes = 15
	}
}

// ParseVocabulary splits a comma-separated vocabulary string into clean unique terms.
func ParseVocabulary(raw string) []string {
	if strings.TrimSpace(raw) == "" {
		return nil
	}
	seen := make(map[string]struct{})
	var terms []string
	for _, part := range strings.Split(raw, ",") {
		term := strings.TrimSpace(part)
		if term == "" {
			continue
		}
		if _, ok := seen[term]; !ok {
			seen[term] = struct{}{}
			terms = append(terms, term)
		}
	}
	return terms
}

// DefaultModelForProvider returns the default transcription model for a given provider.
func DefaultModelForProvider(provider string) string {
	switch strings.ToLower(strings.TrimSpace(provider)) {
	case "openai":
		return "whisper-1"
	case "groq":
		return "whisper-large-v3-turbo"
	default:
		return "gemini-transcribe-1"
	}
}

// ExpandPath expands a leading "~" or "~/" to the current user's home directory.
func ExpandPath(p string) string {
	p = strings.TrimSpace(p)
	if p == "" {
		return p
	}
	if p == "~" {
		if home, err := os.UserHomeDir(); err == nil {
			return home
		}
		return p
	}
	if strings.HasPrefix(p, "~/") || strings.HasPrefix(p, `~\`) {
		if home, err := os.UserHomeDir(); err == nil {
			return filepath.Join(home, p[2:])
		}
	}
	return p
}

func GetConfigDir() (string, error) {
	home, err := os.UserHomeDir()
	if err != nil {
		return "", err
	}
	configDir := filepath.Join(home, ".echomind")
	if _, err := os.Stat(configDir); os.IsNotExist(err) {
		err := os.MkdirAll(configDir, 0755)
		if err != nil {
			return "", err
		}
	}
	return configDir, nil
}

func GetConfigFile() (string, error) {
	dir, err := GetConfigDir()
	if err != nil {
		return "", err
	}
	return filepath.Join(dir, "config.json"), nil
}

func Load() (Config, error) {
	file, err := GetConfigFile()
	if err != nil {
		return Config{}, err
	}

	if _, err := os.Stat(file); os.IsNotExist(err) {
		return DefaultConfig(), nil
	}

	data, err := os.ReadFile(file)
	if err != nil {
		return Config{}, err
	}

	var cfg Config
	err = json.Unmarshal(data, &cfg)
	if err != nil {
		return Config{}, err
	}

	applyDefaults(&cfg)
	return cfg, nil
}

func Save(cfg Config) error {
	applyDefaults(&cfg)
	cfg.DefaultDirectory = ExpandPath(cfg.DefaultDirectory)

	file, err := GetConfigFile()
	if err != nil {
		return err
	}

	data, err := json.MarshalIndent(cfg, "", "  ")
	if err != nil {
		return err
	}

	return os.WriteFile(file, data, 0644)
}
