package transcribe

import (
	"context"
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"echomind/internal/audio"
	"echomind/internal/config"
)

func TestGeminiTranscriberInline(t *testing.T) {
	var gotAPIKey string
	var gotPath string
	var gotBody geminiGenerateRequest

	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		gotAPIKey = r.Header.Get("x-goog-api-key")
		gotPath = r.URL.Path
		data, err := io.ReadAll(r.Body)
		if err != nil {
			t.Fatalf("read body: %v", err)
		}
		if err := json.Unmarshal(data, &gotBody); err != nil {
			t.Fatalf("unmarshal request: %v", err)
		}
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(`{
			"candidates": [{
				"content": {
					"parts": [{"text": "Hello from EchoMind."}]
				},
				"finishReason": "STOP"
			}]
		}`))
	}))
	defer srv.Close()

	tr := NewGeminiTranscriber("test-key", "gemini-transcribe-1", srv.URL)
	text, err := tr.Transcribe(context.Background(), []byte("RIFFfakewav"), "audio/wav", "")
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	if text != "Hello from EchoMind." {
		t.Fatalf("got %q, want %q", text, "Hello from EchoMind.")
	}
	if gotAPIKey != "test-key" {
		t.Fatalf("got api key %q, want %q", gotAPIKey, "test-key")
	}
	if gotPath != "/v1beta/models/gemini-transcribe-1:generateContent" {
		t.Fatalf("got path %q", gotPath)
	}
	if gotBody.GenerationConfig == nil || gotBody.GenerationConfig.AudioTranscriptionConfig == nil {
		t.Fatalf("expected audioTranscriptionConfig on dedicated model")
	}
	if gotBody.GenerationConfig.AudioTranscriptionConfig.Mode != "SMART" {
		t.Fatalf("expected SMART mode, got %q", gotBody.GenerationConfig.AudioTranscriptionConfig.Mode)
	}
}

func TestGeminiDiarizationAndCustomVocab(t *testing.T) {
	var gotBody geminiGenerateRequest

	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		data, _ := io.ReadAll(r.Body)
		_ = json.Unmarshal(data, &gotBody)

		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(`{
			"candidates": [{
				"content": {
					"parts": [
						{"text": "Hello Bob.", "audioTranscription": {"text": "Hello Bob.", "speakerLabel": "spk:0", "languageCode": "en"}},
						{"text": "How are you?", "audioTranscription": {"text": "How are you?", "speakerLabel": "spk:0", "languageCode": "en"}},
						{"text": "Doing great!", "audioTranscription": {"text": "Doing great!", "speakerLabel": "spk:1", "languageCode": "en"}}
					]
				},
				"finishReason": "STOP"
			}]
		}`))
	}))
	defer srv.Close()

	tr := NewGeminiTranscriber("test-key", "gemini-transcribe-1", srv.URL)
	res, err := tr.TranscribeWithOptions(context.Background(), []byte("RIFFwav"), "audio/wav", TranscribeOptions{
		Mode:             "smart",
		Diarization:      true,
		CustomVocabulary: []string{"EchoMind"},
	})
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	cfg := gotBody.GenerationConfig.AudioTranscriptionConfig
	if cfg.Mode != "VERBATIM" || !cfg.Diarization || len(cfg.CustomVocabulary) != 1 {
		t.Fatalf("unexpected audioTranscriptionConfig: %+v", cfg)
	}
	want := "Speaker 1: Hello Bob. How are you?\nSpeaker 2: Doing great!"
	if res.Text != want {
		t.Fatalf("got:\n%s\nwant:\n%s", res.Text, want)
	}
	if res.LanguageCode != "en" {
		t.Fatalf("expected language en, got %q", res.LanguageCode)
	}
}

func TestGeminiRoutesTimestampsToMultimodal(t *testing.T) {
	var gotPath string

	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		gotPath = r.URL.Path
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(`{
			"candidates": [{
				"content": {"parts": [{"text": "[00:05] Speaker 1: Testing timestamps."}]},
				"finishReason": "STOP"
			}]
		}`))
	}))
	defer srv.Close()

	tr := NewGeminiTranscriber("test-key", "gemini-transcribe-1", srv.URL)
	res, err := tr.TranscribeWithOptions(context.Background(), []byte("RIFFwav"), "audio/wav", TranscribeOptions{
		Diarization: true,
		Timestamps:  true,
	})
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	if gotPath != "/v1beta/models/"+defaultMultimodalModel+":generateContent" {
		t.Fatalf("expected multimodal routing, got path %s", gotPath)
	}
	if res.Model != defaultMultimodalModel {
		t.Fatalf("expected effective model %s, got %s", defaultMultimodalModel, res.Model)
	}
}

func TestShiftTimestampsAndBatches(t *testing.T) {
	shifted := ShiftTimestamps("[00:15] Hello\n[09:50] Wrap up", 10*time.Minute)
	want := "[10:15] Hello\n[19:50] Wrap up"
	if shifted != want {
		t.Fatalf("ShiftTimestamps = %q, want %q", shifted, want)
	}

	overHour := ShiftTimestamps("[55:00] Long meeting", 10*time.Minute)
	if overHour != "[01:05:00] Long meeting" {
		t.Fatalf("ShiftTimestamps hour rollover = %q", overHour)
	}

	callCount := 0
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		callCount++
		w.Header().Set("Content-Type", "application/json")
		if callCount == 1 {
			_, _ = w.Write([]byte(`{"candidates":[{"content":{"parts":[{"text":"[00:10] First batch."}]},"finishReason":"STOP"}]}`))
		} else {
			_, _ = w.Write([]byte(`{"candidates":[{"content":{"parts":[{"text":"[00:25] Second batch."}]},"finishReason":"STOP"}]}`))
		}
	}))
	defer srv.Close()

	tr := NewGeminiTranscriber("test-key", "gemini-3.5-flash-lite", srv.URL)
	chunks := []audio.AudioChunk{
		{Data: []byte("chunk1"), MimeType: "audio/wav", Offset: 0},
		{Data: []byte("chunk2"), MimeType: "audio/wav", Offset: 15 * time.Minute},
	}

	res, err := TranscribeBatches(context.Background(), tr, chunks, TranscribeOptions{Timestamps: true}, nil)
	if err != nil {
		t.Fatalf("TranscribeBatches failed: %v", err)
	}
	if res.BatchCount != 2 {
		t.Fatalf("expected BatchCount 2, got %d", res.BatchCount)
	}
	wantMerged := "[00:10] First batch.\n\n[15:25] Second batch."
	if res.Text != wantMerged {
		t.Fatalf("got merged:\n%s\nwant:\n%s", res.Text, wantMerged)
	}
}

func TestTranscribeBatchesSkipsSilentChunk(t *testing.T) {
	callCount := 0
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		callCount++
		w.Header().Set("Content-Type", "application/json")
		if callCount == 1 {
			_, _ = w.Write([]byte(`{"candidates":[{"content":{"parts":[{"text":"First batch speech."}]},"finishReason":"STOP"}]}`))
		} else {
			// Batch 2 has no speech / instrumental outro -> STOP with empty parts
			_, _ = w.Write([]byte(`{"candidates":[{"finishReason":"STOP"}]}`))
		}
	}))
	defer srv.Close()

	tr := NewGeminiTranscriber("test-key", "gemini-transcribe-1", srv.URL)
	chunks := []audio.AudioChunk{
		{Data: []byte("chunk1"), MimeType: "audio/wav", Offset: 0},
		{Data: []byte("chunk2"), MimeType: "audio/wav", Offset: 10 * time.Minute},
	}

	res, err := TranscribeBatches(context.Background(), tr, chunks, TranscribeOptions{}, nil)
	if err != nil {
		t.Fatalf("expected silent chunk to be skipped cleanly, got error: %v", err)
	}
	if res.Text != "First batch speech." {
		t.Fatalf("got %q, want %q", res.Text, "First batch speech.")
	}
}

func TestGeminiTranscriberAPIError(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(http.StatusBadRequest)
		_, _ = w.Write([]byte(`{"error":{"code":400,"message":"Invalid key","status":"INVALID_ARGUMENT"}}`))
	}))
	defer srv.Close()

	tr := NewGeminiTranscriber("bad-key", "gemini-transcribe-1", srv.URL)
	_, err := tr.Transcribe(context.Background(), []byte("RIFFfakewav"), "audio/wav", "")
	if err == nil || !strings.Contains(err.Error(), "Invalid key") {
		t.Fatalf("expected Invalid key error, got %v", err)
	}
}

func TestOpenAITranscriber(t *testing.T) {
	var gotAuth string
	var gotPath string

	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		gotAuth = r.Header.Get("Authorization")
		gotPath = r.URL.Path
		if err := r.ParseMultipartForm(1 << 20); err != nil {
			t.Fatalf("parse multipart: %v", err)
		}
		if r.FormValue("model") != "whisper-1" {
			t.Fatalf("unexpected model: %s", r.FormValue("model"))
		}
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(`{"text":"Transcribed by Whisper."}`))
	}))
	defer srv.Close()

	tr := NewOpenAITranscriber("openai", "sk-test", "whisper-1", srv.URL)
	text, err := tr.Transcribe(context.Background(), []byte("RIFFfakewav"), "audio/wav", "")
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	if text != "Transcribed by Whisper." {
		t.Fatalf("got %q", text)
	}
	if gotAuth != "Bearer sk-test" {
		t.Fatalf("got auth %q", gotAuth)
	}
	if gotPath != "/audio/transcriptions" {
		t.Fatalf("got path %q", gotPath)
	}
}

func TestResolveAPIKeyAndFactory(t *testing.T) {
	t.Setenv("GEMINI_API_KEY", "env-gemini-key")
	cfg := config.DefaultConfig()
	tr, err := New(cfg)
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	if tr.Name() != "gemini" || tr.Model() != "gemini-transcribe-1" {
		t.Fatalf("unexpected transcriber: %s %s", tr.Name(), tr.Model())
	}

	if got := DetectMimeType("note.mp3"); got != "audio/mpeg" {
		t.Fatalf("DetectMimeType(note.mp3) = %q", got)
	}
}
