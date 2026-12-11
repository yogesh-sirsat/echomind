package ui

import (
	"bytes"
	"strings"
	"testing"
)

func TestOpenTargetForFinished(t *testing.T) {
	audioOnly := RecordModel{
		audioSaved: true,
		filePath:   "/tmp/notes/rec.wav",
	}
	if got := audioOnly.openTargetForFinished(); got != "/tmp/notes/rec.wav" {
		t.Fatalf("audioOnly target = %q", got)
	}

	transcriptOnly := RecordModel{
		transcriptSaved: true,
		transcriptPath:  "/tmp/notes/rec.txt",
	}
	if got := transcriptOnly.openTargetForFinished(); got != "/tmp/notes/rec.txt" {
		t.Fatalf("transcriptOnly target = %q", got)
	}

	both := RecordModel{
		audioSaved:      true,
		filePath:        "/tmp/notes/rec.wav",
		transcriptSaved: true,
		transcriptPath:  "/tmp/notes/rec.md",
	}
	if got := both.openTargetForFinished(); got != "/tmp/notes" {
		t.Fatalf("both saved target = %q, want parent folder /tmp/notes", got)
	}
}

func TestSavingTranscriptFieldCount(t *testing.T) {
	bothAtOnce := RecordModel{saveAudioWithTranscript: true}
	if got := bothAtOnce.savingTranscriptFieldCount(); got != 4 {
		t.Fatalf("saveAudioWithTranscript fields = %d, want 4", got)
	}

	audioAlreadySaved := RecordModel{audioSaved: true}
	if got := audioAlreadySaved.savingTranscriptFieldCount(); got != 2 {
		t.Fatalf("audioSaved fields = %d, want 2", got)
	}

	transcriptOnly := RecordModel{}
	if got := transcriptOnly.savingTranscriptFieldCount(); got != 3 {
		t.Fatalf("transcriptOnly fields = %d, want 3", got)
	}
}

func TestNormalizeWaveformLevelSilenceAndSpeech(t *testing.T) {
	noise := 0.02
	peak := 0.08

	// Steady 0.02 background noise should adapt and gate cleanly to 0
	var norm float64
	for i := 0; i < 40; i++ {
		norm, noise, peak = normalizeWaveformLevel(0.02, noise, peak)
	}
	if norm != 0 {
		t.Fatalf("expected steady background noise to gate to 0, got %f", norm)
	}

	// Moderate speech above noise should be strictly between 0 and 1 (not pegged!)
	soft, _, _ := normalizeWaveformLevel(0.05, noise, peak)
	loud, _, _ := normalizeWaveformLevel(0.15, noise, peak)
	if soft <= 0 || soft >= 0.9 {
		t.Fatalf("expected moderate speech in (0, 0.9), got %f", soft)
	}
	if loud <= soft || loud > 1.0 {
		t.Fatalf("expected louder speech (%f) > soft (%f) and <= 1.0", loud, soft)
	}
}

func TestWriteOSC52To(t *testing.T) {
	var buf bytes.Buffer
	if err := writeOSC52To(&buf, "hello echomind"); err != nil {
		t.Fatalf("writeOSC52To failed: %v", err)
	}
	got := buf.String()
	// Base64("hello echomind") == "aGVsbG8gZWNob21pbmQ="
	if !strings.Contains(got, "\x1b]52;c;aGVsbG8gZWNob21pbmQ=") {
		t.Fatalf("unexpected OSC52 sequence: %q", got)
	}
}
