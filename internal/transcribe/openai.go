package transcribe

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"mime/multipart"
	"net/http"
	"strings"
	"time"
)

const defaultOpenAIBaseURL = "https://api.openai.com/v1"

// OpenAITranscriber implements Transcriber and TextProcessor for OpenAI and compatible APIs (e.g. Groq).
type OpenAITranscriber struct {
	provider   string
	apiKey     string
	model      string
	baseURL    string
	httpClient *http.Client
}

func NewOpenAITranscriber(provider, apiKey, model, baseURL string) *OpenAITranscriber {
	if provider == "" {
		provider = "openai"
	}
	if model == "" {
		model = "whisper-1"
	}
	if baseURL == "" {
		baseURL = defaultOpenAIBaseURL
	}
	baseURL = strings.TrimRight(baseURL, "/")

	return &OpenAITranscriber{
		provider: provider,
		apiKey:   apiKey,
		model:    model,
		baseURL:  baseURL,
		httpClient: &http.Client{
			Timeout: 3 * time.Minute,
		},
	}
}

func (o *OpenAITranscriber) Name() string  { return o.provider }
func (o *OpenAITranscriber) Model() string { return o.model }

type openAITranscriptionResponse struct {
	Text  string `json:"text"`
	Error *struct {
		Message string `json:"message"`
		Type    string `json:"type"`
	} `json:"error,omitempty"`
}

func (o *OpenAITranscriber) Transcribe(ctx context.Context, audioData []byte, mimeType string, prompt string) (string, error) {
	opts := TranscribeOptions{
		Mode:         "smart",
		CustomPrompt: strings.TrimSpace(prompt),
	}
	res, err := o.TranscribeWithOptions(ctx, audioData, mimeType, opts)
	if err != nil {
		return "", err
	}
	return res.Text, nil
}

func (o *OpenAITranscriber) TranscribeWithOptions(ctx context.Context, audioData []byte, mimeType string, opts TranscribeOptions) (TranscribeResult, error) {
	if len(audioData) == 0 {
		return TranscribeResult{}, fmt.Errorf("cannot transcribe empty audio")
	}

	ext := extForMime(mimeType)
	var body bytes.Buffer
	writer := multipart.NewWriter(&body)

	part, err := writer.CreateFormFile("file", "audio"+ext)
	if err != nil {
		return TranscribeResult{}, err
	}
	if _, err := part.Write(audioData); err != nil {
		return TranscribeResult{}, err
	}

	if err := writer.WriteField("model", o.model); err != nil {
		return TranscribeResult{}, err
	}

	// Whisper supports prompt hints (e.g. custom vocabulary or style)
	var promptHints []string
	if len(opts.CustomVocabulary) > 0 {
		promptHints = append(promptHints, strings.Join(opts.CustomVocabulary, ", "))
	}
	if opts.CustomPrompt != "" {
		promptHints = append(promptHints, opts.CustomPrompt)
	}
	if len(promptHints) > 0 {
		if err := writer.WriteField("prompt", strings.Join(promptHints, ". ")); err != nil {
			return TranscribeResult{}, err
		}
	}

	if err := writer.Close(); err != nil {
		return TranscribeResult{}, err
	}

	endpoint := fmt.Sprintf("%s/audio/transcriptions", o.baseURL)
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, endpoint, &body)
	if err != nil {
		return TranscribeResult{}, err
	}
	req.Header.Set("Content-Type", writer.FormDataContentType())
	req.Header.Set("Authorization", "Bearer "+o.apiKey)

	resp, err := o.httpClient.Do(req)
	if err != nil {
		return TranscribeResult{}, fmt.Errorf("calling %s API: %w", o.provider, err)
	}
	defer resp.Body.Close()

	respBytes, err := io.ReadAll(resp.Body)
	if err != nil {
		return TranscribeResult{}, fmt.Errorf("reading %s API response: %w", o.provider, err)
	}

	var parsed openAITranscriptionResponse
	if err := json.Unmarshal(respBytes, &parsed); err != nil {
		if resp.StatusCode >= 400 {
			return TranscribeResult{}, fmt.Errorf("%s API HTTP %d: %s", o.provider, resp.StatusCode, strings.TrimSpace(string(respBytes)))
		}
		return TranscribeResult{}, fmt.Errorf("parsing %s API response: %w", o.provider, err)
	}

	if parsed.Error != nil {
		return TranscribeResult{}, fmt.Errorf("%s API error (%s): %s", o.provider, parsed.Error.Type, parsed.Error.Message)
	}
	if resp.StatusCode >= 400 {
		return TranscribeResult{}, fmt.Errorf("%s API HTTP %d: %s", o.provider, resp.StatusCode, strings.TrimSpace(string(respBytes)))
	}

	result := strings.TrimSpace(parsed.Text)
	if result == "" {
		return TranscribeResult{}, fmt.Errorf("%s returned an empty transcription", o.provider)
	}
	return TranscribeResult{
		Text:  result,
		Model: o.model,
	}, nil
}

// ProcessText uses the OpenAI-compatible chat completions API for post-transcription tasks.
func (o *OpenAITranscriber) ProcessText(ctx context.Context, instruction string, text string) (string, error) {
	chatModel := "gpt-4o-mini"
	if o.provider == "groq" {
		chatModel = "llama-3.3-70b-versatile"
	}

	payload, err := json.Marshal(map[string]any{
		"model": chatModel,
		"messages": []map[string]string{
			{"role": "system", "content": instruction},
			{"role": "user", "content": text},
		},
	})
	if err != nil {
		return "", err
	}

	endpoint := fmt.Sprintf("%s/chat/completions", o.baseURL)
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, endpoint, bytes.NewReader(payload))
	if err != nil {
		return "", err
	}
	req.Header.Set("Content-Type", "application/json")
	req.Header.Set("Authorization", "Bearer "+o.apiKey)

	resp, err := o.httpClient.Do(req)
	if err != nil {
		return "", fmt.Errorf("calling %s chat API: %w", o.provider, err)
	}
	defer resp.Body.Close()

	respBytes, err := io.ReadAll(resp.Body)
	if err != nil {
		return "", err
	}

	var parsed struct {
		Choices []struct {
			Message struct {
				Content string `json:"content"`
			} `json:"message"`
		} `json:"choices"`
		Error *struct {
			Message string `json:"message"`
		} `json:"error,omitempty"`
	}
	if err := json.Unmarshal(respBytes, &parsed); err != nil {
		return "", fmt.Errorf("parsing %s chat response: %w", o.provider, err)
	}
	if parsed.Error != nil {
		return "", fmt.Errorf("%s API error: %s", o.provider, parsed.Error.Message)
	}
	if len(parsed.Choices) == 0 {
		return "", fmt.Errorf("%s returned empty response", o.provider)
	}
	return strings.TrimSpace(parsed.Choices[0].Message.Content), nil
}

func extForMime(mimeType string) string {
	switch strings.ToLower(mimeType) {
	case "audio/mpeg":
		return ".mp3"
	case "audio/flac":
		return ".flac"
	case "audio/ogg":
		return ".ogg"
	case "audio/mp4":
		return ".m4a"
	case "audio/webm":
		return ".webm"
	default:
		return ".wav"
	}
}
