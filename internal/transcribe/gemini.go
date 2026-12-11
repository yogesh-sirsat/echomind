package transcribe

import (
	"bytes"
	"context"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"strconv"
	"strings"
	"time"
)

const (
	defaultGeminiBaseURL       = "https://generativelanguage.googleapis.com"
	defaultGeminiModel         = "gemini-transcribe-1"
	defaultMultimodalModel     = "gemini-3.5-flash-lite"
	maxInlineAudioBytes        = 14 * 1024 * 1024 // keep inline base64 under Gemini's 20 MB request limit
)

// GeminiTranscriber implements Transcriber and TextProcessor using the Google Gemini REST API.
type GeminiTranscriber struct {
	apiKey     string
	model      string
	baseURL    string
	httpClient *http.Client
}

func NewGeminiTranscriber(apiKey, model, baseURL string) *GeminiTranscriber {
	if model == "" {
		model = defaultGeminiModel
	}
	if baseURL == "" {
		baseURL = defaultGeminiBaseURL
	}
	baseURL = strings.TrimRight(baseURL, "/")

	return &GeminiTranscriber{
		apiKey:  apiKey,
		model:   model,
		baseURL: baseURL,
		httpClient: &http.Client{
			Timeout: 3 * time.Minute,
		},
	}
}

func (g *GeminiTranscriber) Name() string  { return "gemini" }
func (g *GeminiTranscriber) Model() string { return g.model }

type geminiGenerateRequest struct {
	Contents         []geminiContent         `json:"contents"`
	GenerationConfig *geminiGenerationConfig `json:"generationConfig,omitempty"`
}

type geminiGenerationConfig struct {
	AudioTranscriptionConfig *geminiAudioTranscriptionConfig `json:"audioTranscriptionConfig,omitempty"`
}

type geminiAudioTranscriptionConfig struct {
	Mode             string   `json:"mode,omitempty"`             // SMART or VERBATIM
	Diarization      bool     `json:"diarization,omitempty"`      // separate speaker labels
	CustomVocabulary []string `json:"customVocabulary,omitempty"` // domain terms / proper names
}

type geminiContent struct {
	Parts []geminiPart `json:"parts"`
}

type geminiPart struct {
	Text       string            `json:"text,omitempty"`
	InlineData *geminiInlineData `json:"inlineData,omitempty"`
	FileData   *geminiFileData   `json:"fileData,omitempty"`
}

type geminiInlineData struct {
	MimeType string `json:"mimeType"`
	Data     string `json:"data"`
}

type geminiFileData struct {
	MimeType string `json:"mimeType"`
	FileURI  string `json:"fileUri"`
}

type geminiAudioTranscriptionPart struct {
	Text         string `json:"text"`
	SpeakerLabel string `json:"speakerLabel"`
	LanguageCode string `json:"languageCode"`
}

type geminiGenerateResponse struct {
	Candidates []struct {
		Content struct {
			Parts []struct {
				Text               string                        `json:"text"`
				AudioTranscription *geminiAudioTranscriptionPart `json:"audioTranscription,omitempty"`
			} `json:"parts"`
		} `json:"content"`
		FinishReason string `json:"finishReason"`
	} `json:"candidates"`
	Error *struct {
		Code    int    `json:"code"`
		Message string `json:"message"`
		Status  string `json:"status"`
	} `json:"error,omitempty"`
}

type geminiFileUploadResponse struct {
	File struct {
		Name     string `json:"name"`
		URI      string `json:"uri"`
		MimeType string `json:"mimeType"`
	} `json:"file"`
	Error *struct {
		Code    int    `json:"code"`
		Message string `json:"message"`
	} `json:"error,omitempty"`
}

func isDedicatedTranscribeModel(model string) bool {
	return strings.Contains(strings.ToLower(model), "transcribe")
}

func (g *GeminiTranscriber) Transcribe(ctx context.Context, audioData []byte, mimeType string, prompt string) (string, error) {
	opts := TranscribeOptions{
		Mode:         "smart",
		CustomPrompt: strings.TrimSpace(prompt),
	}
	res, err := g.TranscribeWithOptions(ctx, audioData, mimeType, opts)
	if err != nil {
		return "", err
	}
	if strings.TrimSpace(res.Text) == "" {
		return "", fmt.Errorf("Gemini returned an empty transcription")
	}
	return res.Text, nil
}

func (g *GeminiTranscriber) TranscribeWithOptions(ctx context.Context, audioData []byte, mimeType string, opts TranscribeOptions) (TranscribeResult, error) {
	if len(audioData) == 0 {
		return TranscribeResult{}, fmt.Errorf("cannot transcribe empty audio")
	}
	if mimeType == "" {
		mimeType = "audio/wav"
	}

	var audioPart geminiPart
	var uploadedFileName string

	if len(audioData) <= maxInlineAudioBytes {
		audioPart = geminiPart{
			InlineData: &geminiInlineData{
				MimeType: mimeType,
				Data:     base64.StdEncoding.EncodeToString(audioData),
			},
		}
	} else {
		fileURI, fileName, err := g.uploadFile(ctx, audioData, mimeType)
		if err != nil {
			return TranscribeResult{}, fmt.Errorf("uploading large audio to Gemini Files API: %w", err)
		}
		uploadedFileName = fileName
		defer func() {
			delCtx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
			defer cancel()
			_ = g.deleteFile(delCtx, uploadedFileName)
		}()
		audioPart = geminiPart{
			FileData: &geminiFileData{
				MimeType: mimeType,
				FileURI:  fileURI,
			},
		}
	}

	targetModel := g.model
	var reqBody geminiGenerateRequest

	// Dedicated models (gemini-transcribe-1, gemini-3.5-transcribe) natively support
	// audioTranscriptionConfig (mode, diarization, customVocabulary).
	// For timestamps, translation, or custom prompt instructions, route to multimodal Gemini.
	needsMultimodal := opts.Timestamps || opts.TranslateTo != "" || opts.CustomPrompt != ""
	if isDedicatedTranscribeModel(targetModel) && !needsMultimodal {
		mode := "SMART"
		if opts.Mode == "verbatim" || opts.Diarization {
			mode = "VERBATIM"
		}
		reqBody = geminiGenerateRequest{
			Contents: []geminiContent{{Parts: []geminiPart{audioPart}}},
			GenerationConfig: &geminiGenerationConfig{
				AudioTranscriptionConfig: &geminiAudioTranscriptionConfig{
					Mode:             mode,
					Diarization:      opts.Diarization,
					CustomVocabulary: opts.CustomVocabulary,
				},
			},
		}
	} else {
		if isDedicatedTranscribeModel(targetModel) {
			targetModel = defaultMultimodalModel
		}
		reqBody = geminiGenerateRequest{
			Contents: []geminiContent{
				{
					Parts: []geminiPart{
						{Text: BuildPrompt(opts)},
						audioPart,
					},
				},
			},
		}
	}

	parsed, err := g.doGenerateContent(ctx, targetModel, reqBody)
	if err != nil {
		return TranscribeResult{}, err
	}

	text, langCode, finishReason := extractTranscriptFromResponse(parsed, opts.Diarization)
	if text == "" {
		// Clean STOP with no text means this audio segment had no detectable speech
		// (e.g. silence or instrumental outro). Let TranscribeBatches skip empty segments.
		if finishReason == "STOP" || finishReason == "" {
			return TranscribeResult{
				Text:         "",
				Model:        targetModel,
				LanguageCode: langCode,
			}, nil
		}
		return TranscribeResult{}, fmt.Errorf("Gemini returned an empty transcription (finishReason=%s)", finishReason)
	}

	return TranscribeResult{
		Text:         text,
		Model:        targetModel,
		LanguageCode: langCode,
	}, nil
}

// ProcessText applies a text instruction (summarize, translate, polish) to an existing transcript.
func (g *GeminiTranscriber) ProcessText(ctx context.Context, instruction string, text string) (string, error) {
	if strings.TrimSpace(text) == "" {
		return "", fmt.Errorf("cannot process empty transcript")
	}

	targetModel := g.model
	if isDedicatedTranscribeModel(targetModel) {
		targetModel = defaultMultimodalModel
	}

	reqBody := geminiGenerateRequest{
		Contents: []geminiContent{
			{
				Parts: []geminiPart{
					{Text: instruction + "\n\n---\n\n" + text},
				},
			},
		},
	}

	parsed, err := g.doGenerateContent(ctx, targetModel, reqBody)
	if err != nil {
		return "", err
	}

	out, _, finishReason := extractTranscriptFromResponse(parsed, false)
	if out == "" {
		return "", fmt.Errorf("Gemini returned an empty response (finishReason=%s)", finishReason)
	}
	return out, nil
}

func (g *GeminiTranscriber) doGenerateContent(ctx context.Context, model string, reqBody geminiGenerateRequest) (geminiGenerateResponse, error) {
	payload, err := json.Marshal(reqBody)
	if err != nil {
		return geminiGenerateResponse{}, err
	}

	endpoint := fmt.Sprintf("%s/v1beta/models/%s:generateContent", g.baseURL, model)
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, endpoint, bytes.NewReader(payload))
	if err != nil {
		return geminiGenerateResponse{}, err
	}
	req.Header.Set("Content-Type", "application/json")
	req.Header.Set("x-goog-api-key", g.apiKey)

	resp, err := g.httpClient.Do(req)
	if err != nil {
		return geminiGenerateResponse{}, fmt.Errorf("calling Gemini API: %w", err)
	}
	defer resp.Body.Close()

	body, err := io.ReadAll(resp.Body)
	if err != nil {
		return geminiGenerateResponse{}, fmt.Errorf("reading Gemini API response: %w", err)
	}

	var parsed geminiGenerateResponse
	if err := json.Unmarshal(body, &parsed); err != nil {
		if resp.StatusCode >= 400 {
			return geminiGenerateResponse{}, fmt.Errorf("Gemini API HTTP %d: %s", resp.StatusCode, strings.TrimSpace(string(body)))
		}
		return geminiGenerateResponse{}, fmt.Errorf("parsing Gemini API response: %w", err)
	}

	if parsed.Error != nil {
		return geminiGenerateResponse{}, fmt.Errorf("Gemini API error (%d %s): %s", parsed.Error.Code, parsed.Error.Status, parsed.Error.Message)
	}
	if resp.StatusCode >= 400 {
		return geminiGenerateResponse{}, fmt.Errorf("Gemini API HTTP %d: %s", resp.StatusCode, strings.TrimSpace(string(body)))
	}
	if len(parsed.Candidates) == 0 {
		return geminiGenerateResponse{}, fmt.Errorf("Gemini returned no candidates")
	}

	return parsed, nil
}

func extractTranscriptFromResponse(parsed geminiGenerateResponse, diarization bool) (text string, langCode string, finishReason string) {
	if len(parsed.Candidates) == 0 {
		return "", "", ""
	}
	cand := parsed.Candidates[0]
	finishReason = cand.FinishReason

	type turn struct {
		speaker string
		chunks  []string
	}

	var turns []turn
	var plain strings.Builder

	for _, part := range cand.Content.Parts {
		if part.AudioTranscription != nil && langCode == "" && part.AudioTranscription.LanguageCode != "" {
			langCode = part.AudioTranscription.LanguageCode
		}

		partText := strings.TrimSpace(part.Text)
		if partText == "" && part.AudioTranscription != nil {
			partText = strings.TrimSpace(part.AudioTranscription.Text)
		}
		if partText == "" {
			continue
		}

		speaker := ""
		if diarization && part.AudioTranscription != nil && part.AudioTranscription.SpeakerLabel != "" {
			speaker = formatSpeakerLabel(part.AudioTranscription.SpeakerLabel)
		}

		if speaker != "" {
			if len(turns) > 0 && turns[len(turns)-1].speaker == speaker {
				turns[len(turns)-1].chunks = append(turns[len(turns)-1].chunks, partText)
			} else {
				turns = append(turns, turn{speaker: speaker, chunks: []string{partText}})
			}
		} else {
			if plain.Len() > 0 {
				plain.WriteByte(' ')
			}
			plain.WriteString(partText)
		}
	}

	if len(turns) > 0 {
		var formatted []string
		for _, t := range turns {
			formatted = append(formatted, fmt.Sprintf("%s: %s", t.speaker, strings.Join(t.chunks, " ")))
		}
		return strings.TrimSpace(strings.Join(formatted, "\n")), langCode, finishReason
	}

	return strings.TrimSpace(plain.String()), langCode, finishReason
}

func formatSpeakerLabel(raw string) string {
	raw = strings.TrimSpace(raw)
	if strings.HasPrefix(raw, "spk:") {
		if idx, err := strconv.Atoi(strings.TrimPrefix(raw, "spk:")); err == nil {
			return fmt.Sprintf("Speaker %d", idx+1)
		}
	}
	if raw == "" {
		return "Speaker"
	}
	return raw
}

func (g *GeminiTranscriber) uploadFile(ctx context.Context, audioData []byte, mimeType string) (fileURI string, fileName string, err error) {
	startURL := fmt.Sprintf("%s/upload/v1beta/files", g.baseURL)
	metaJSON := []byte(`{"file":{"display_name":"echomind-recording"}}`)

	startReq, err := http.NewRequestWithContext(ctx, http.MethodPost, startURL, bytes.NewReader(metaJSON))
	if err != nil {
		return "", "", err
	}
	startReq.Header.Set("x-goog-api-key", g.apiKey)
	startReq.Header.Set("X-Goog-Upload-Protocol", "resumable")
	startReq.Header.Set("X-Goog-Upload-Command", "start")
	startReq.Header.Set("X-Goog-Upload-Header-Content-Length", fmt.Sprintf("%d", len(audioData)))
	startReq.Header.Set("X-Goog-Upload-Header-Content-Type", mimeType)
	startReq.Header.Set("Content-Type", "application/json")

	startResp, err := g.httpClient.Do(startReq)
	if err != nil {
		return "", "", err
	}
	startResp.Body.Close()

	if startResp.StatusCode >= 400 {
		return "", "", fmt.Errorf("upload start failed with HTTP %d", startResp.StatusCode)
	}

	uploadURL := startResp.Header.Get("X-Goog-Upload-URL")
	if uploadURL == "" {
		return "", "", fmt.Errorf("missing X-Goog-Upload-URL header from Gemini")
	}

	uploadReq, err := http.NewRequestWithContext(ctx, http.MethodPost, uploadURL, bytes.NewReader(audioData))
	if err != nil {
		return "", "", err
	}
	uploadReq.Header.Set("Content-Length", fmt.Sprintf("%d", len(audioData)))
	uploadReq.Header.Set("X-Goog-Upload-Offset", "0")
	uploadReq.Header.Set("X-Goog-Upload-Command", "upload, finalize")

	uploadResp, err := g.httpClient.Do(uploadReq)
	if err != nil {
		return "", "", err
	}
	defer uploadResp.Body.Close()

	respBody, err := io.ReadAll(uploadResp.Body)
	if err != nil {
		return "", "", err
	}
	if uploadResp.StatusCode >= 400 {
		return "", "", fmt.Errorf("file upload failed HTTP %d: %s", uploadResp.StatusCode, strings.TrimSpace(string(respBody)))
	}

	var uploaded geminiFileUploadResponse
	if err := json.Unmarshal(respBody, &uploaded); err != nil {
		return "", "", err
	}
	if uploaded.Error != nil {
		return "", "", fmt.Errorf("file upload API error: %s", uploaded.Error.Message)
	}
	if uploaded.File.URI == "" {
		return "", "", fmt.Errorf("empty file URI in upload response")
	}

	return uploaded.File.URI, uploaded.File.Name, nil
}

func (g *GeminiTranscriber) deleteFile(ctx context.Context, fileName string) error {
	if fileName == "" {
		return nil
	}
	endpoint := fmt.Sprintf("%s/v1beta/%s", g.baseURL, strings.TrimPrefix(fileName, "/"))
	req, err := http.NewRequestWithContext(ctx, http.MethodDelete, endpoint, nil)
	if err != nil {
		return err
	}
	req.Header.Set("x-goog-api-key", g.apiKey)
	resp, err := g.httpClient.Do(req)
	if err != nil {
		return err
	}
	resp.Body.Close()
	return nil
}
