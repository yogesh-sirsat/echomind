package ui

import "testing"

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
