package transcribe

import (
	"context"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"time"

	"echomind/internal/audio"
	"echomind/internal/config"
)

const DefaultPrompt = "Transcribe the spoken audio accurately with natural punctuation and paragraph breaks. Return only the transcription text, without any extra commentary or markdown code fences."

// TranscribeResult contains the transcript text plus metadata returned by the model.
type TranscribeResult struct {
	Text         string
	Model        string
	LanguageCode string
}

// Transcriber defines a pluggable AI speech-to-text provider.
type Transcriber interface {
	Name() string
	Model() string
	Transcribe(ctx context.Context, audioData []byte, mimeType string, prompt string) (string, error)
	TranscribeWithOptions(ctx context.Context, audioData []byte, mimeType string, opts TranscribeOptions) (TranscribeResult, error)
}

// TextProcessor defines optional post-transcription AI actions (summarize, translate, polish).
type TextProcessor interface {
	ProcessText(ctx context.Context, instruction string, text string) (string, error)
}

// New creates a Transcriber from the user's configuration.
func New(cfg config.Config) (Transcriber, error) {
	provider := strings.ToLower(strings.TrimSpace(cfg.AIProvider))
	if provider == "" {
		provider = "gemini"
	}

	model := strings.TrimSpace(cfg.AIModel)
	if model == "" {
		model = config.DefaultModelForProvider(provider)
	}

	apiKey, err := ResolveAPIKey(provider, cfg.APIKey)
	if err != nil {
		return nil, err
	}

	switch provider {
	case "gemini", "google":
		return NewGeminiTranscriber(apiKey, model, cfg.AIBaseURL), nil
	case "openai":
		return NewOpenAITranscriber("openai", apiKey, model, cfg.AIBaseURL), nil
	case "groq":
		baseURL := cfg.AIBaseURL
		if baseURL == "" {
			baseURL = "https://api.groq.com/openai/v1"
		}
		return NewOpenAITranscriber("groq", apiKey, model, baseURL), nil
	default:
		return nil, fmt.Errorf("unsupported AI provider %q (supported: gemini, openai, groq)", cfg.AIProvider)
	}
}

// ResolveAPIKey checks config.APIKey first, then standard provider environment variables.
func ResolveAPIKey(provider, configuredKey string) (string, error) {
	if k := strings.TrimSpace(configuredKey); k != "" {
		return k, nil
	}

	var envVars []string
	switch strings.ToLower(strings.TrimSpace(provider)) {
	case "", "gemini", "google":
		envVars = []string{"GEMINI_API_KEY", "GOOGLE_API_KEY", "ECHOMIND_API_KEY"}
	case "openai":
		envVars = []string{"OPENAI_API_KEY", "ECHOMIND_API_KEY"}
	case "groq":
		envVars = []string{"GROQ_API_KEY", "ECHOMIND_API_KEY"}
	default:
		envVars = []string{"ECHOMIND_API_KEY"}
	}

	for _, name := range envVars {
		if val := strings.TrimSpace(os.Getenv(name)); val != "" {
			return val, nil
		}
	}

	return "", fmt.Errorf("missing API key for %s: set %s or configure api_key in 'echomind config'", provider, strings.Join(envVars, " / "))
}

// DetectMimeType infers the audio MIME type from a file extension.
func DetectMimeType(path string) string {
	switch strings.ToLower(filepath.Ext(path)) {
	case ".wav":
		return "audio/wav"
	case ".mp3":
		return "audio/mpeg"
	case ".flac":
		return "audio/flac"
	case ".ogg", ".oga":
		return "audio/ogg"
	case ".m4a", ".mp4":
		return "audio/mp4"
	case ".webm":
		return "audio/webm"
	case ".aac":
		return "audio/aac"
	default:
		return "audio/wav"
	}
}

// TranscribeFile reads an audio file (splitting into batches if longer than BatchMinutes) and transcribes it.
func TranscribeFile(ctx context.Context, t Transcriber, path string, prompt string) (string, error) {
	opts := TranscribeOptions{
		Mode:         "smart",
		CustomPrompt: strings.TrimSpace(prompt),
	}
	res, err := TranscribeFileWithOptions(ctx, t, path, 10*time.Minute, opts, nil)
	if err != nil {
		return "", err
	}
	return res.Text, nil
}

// TranscribeFileWithOptions reads an audio file, splits long audio into batches, and transcribes with options.
func TranscribeFileWithOptions(
	ctx context.Context,
	t Transcriber,
	path string,
	maxBatchDuration time.Duration,
	opts TranscribeOptions,
	onProgress func(batchNum, totalBatches int),
) (BatchResult, error) {
	mimeType := DetectMimeType(path)
	chunks, err := audio.SplitAudioFile(path, mimeType, maxBatchDuration)
	if err != nil {
		return BatchResult{}, err
	}
	return TranscribeBatches(ctx, t, chunks, opts, onProgress)
}

// ProcessTranscript applies a post-transcription AI action ("summarize", "translate", "cleanup") to text.
func ProcessTranscript(ctx context.Context, cfg config.Config, action string, targetLang string, transcript string) (string, error) {
	tr, err := New(cfg)
	if err != nil {
		return "", err
	}
	tp, ok := tr.(TextProcessor)
	if !ok {
		return "", fmt.Errorf("provider %s does not support post-transcription text processing", tr.Name())
	}

	var instruction string
	switch strings.ToLower(strings.TrimSpace(action)) {
	case "summarize", "summary":
		instruction = "Summarize this transcript concisely. Include a brief overview paragraph followed by bulleted Key Points and Action Items (if any). Do not invent facts not in the transcript."
	case "translate":
		if strings.TrimSpace(targetLang) == "" {
			targetLang = "English"
		}
		instruction = fmt.Sprintf("Translate the following transcript accurately into %s while preserving any speaker labels and timestamps. Return only the translated transcript.", targetLang)
	case "cleanup", "polish":
		instruction = "Clean up this transcript for readability: fix punctuation, capitalization, and paragraph breaks, and remove filler words while preserving the original meaning, speaker labels, and timestamps. Return only the cleaned transcript."
	default:
		instruction = action
	}

	return tp.ProcessText(ctx, instruction, transcript)
}
