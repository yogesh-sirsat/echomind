package config

import (
	"os"
	"path/filepath"
	"testing"
)

func TestDefaultModelForProvider(t *testing.T) {
	if got := DefaultModelForProvider("gemini"); got != "gemini-transcribe-1" {
		t.Fatalf("gemini default = %q", got)
	}
	if got := DefaultModelForProvider("openai"); got != "whisper-1" {
		t.Fatalf("openai default = %q", got)
	}
	if got := DefaultModelForProvider("groq"); got != "whisper-large-v3-turbo" {
		t.Fatalf("groq default = %q", got)
	}
}

func TestExpandPath(t *testing.T) {
	home, err := os.UserHomeDir()
	if err != nil {
		t.Skip("no home dir")
	}
	if got := ExpandPath("~/Recordings"); got != filepath.Join(home, "Recordings") {
		t.Fatalf("ExpandPath(~/Recordings) = %q", got)
	}
	if got := ExpandPath("/tmp/audio"); got != "/tmp/audio" {
		t.Fatalf("ExpandPath(/tmp/audio) = %q", got)
	}
}

func TestParseVocabularyAndBatchDefaults(t *testing.T) {
	terms := ParseVocabulary(" EchoMind, Kubernetes , , EchoMind, PostgreSQL ")
	if len(terms) != 3 || terms[0] != "EchoMind" || terms[1] != "Kubernetes" || terms[2] != "PostgreSQL" {
		t.Fatalf("unexpected vocabulary terms: %v", terms)
	}

	cfg := Config{BatchMinutes: 30}
	applyDefaults(&cfg)
	if cfg.BatchMinutes != 15 {
		t.Fatalf("expected BatchMinutes capped at 15, got %d", cfg.BatchMinutes)
	}
	if cfg.TranscriptionMode != "smart" {
		t.Fatalf("expected default TranscriptionMode smart, got %q", cfg.TranscriptionMode)
	}
}
