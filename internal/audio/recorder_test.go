package audio

import (
	"bytes"
	"encoding/binary"
	"testing"
	"time"
)

func TestEncodeWAVSamples(t *testing.T) {
	samples := []float32{0.0, 0.5, -0.5, 1.5, -1.5}
	wavBytes, err := EncodeWAVSamples(samples, 44100)
	if err != nil {
		t.Fatalf("EncodeWAVSamples failed: %v", err)
	}

	expectedLen := 44 + len(samples)*2
	if len(wavBytes) != expectedLen {
		t.Fatalf("expected %d bytes, got %d", expectedLen, len(wavBytes))
	}
	if !bytes.Equal(wavBytes[0:4], []byte("RIFF")) || !bytes.Equal(wavBytes[8:12], []byte("WAVE")) {
		t.Fatalf("invalid RIFF/WAVE header")
	}

	sampleRate := binary.LittleEndian.Uint32(wavBytes[24:28])
	if sampleRate != 44100 {
		t.Fatalf("expected sample rate 44100, got %d", sampleRate)
	}

	// Clamped samples at index 3 and 4 should be +32767 and -32767
	s3 := int16(binary.LittleEndian.Uint16(wavBytes[44+3*2 : 44+4*2]))
	s4 := int16(binary.LittleEndian.Uint16(wavBytes[44+4*2 : 44+5*2]))
	if s3 != 32767 || s4 != -32767 {
		t.Fatalf("expected clamped PCM values 32767/-32767, got %d/%d", s3, s4)
	}
}

func TestEncodeWAVSamplesEmpty(t *testing.T) {
	if _, err := EncodeWAVSamples(nil, 44100); err == nil {
		t.Fatalf("expected error on empty samples")
	}
}

func TestSplitSamplesToWAVBatches(t *testing.T) {
	// 5 seconds at 16 kHz = 80000 samples -> split with max 2s => 3 balanced chunks (~1.67s each)
	samples := make([]float32, 16000*5)
	for i := range samples {
		samples[i] = 0.1
	}

	chunks, err := SplitSamplesToWAVBatches(samples, 16000, 2*time.Second)
	if err != nil {
		t.Fatalf("SplitSamplesToWAVBatches failed: %v", err)
	}
	if len(chunks) != 3 {
		t.Fatalf("expected 3 chunks, got %d", len(chunks))
	}
	if chunks[0].Offset != 0 || chunks[1].Offset <= chunks[0].Offset || chunks[2].Offset <= chunks[1].Offset {
		t.Fatalf("unexpected non-increasing chunk offsets: %v, %v, %v", chunks[0].Offset, chunks[1].Offset, chunks[2].Offset)
	}
	for i, ch := range chunks {
		if ch.Duration > 2*time.Second {
			t.Fatalf("chunk %d duration %v exceeds max 2s", i, ch.Duration)
		}
		if ch.MimeType != "audio/wav" || !bytes.Equal(ch.Data[0:4], []byte("RIFF")) {
			t.Fatalf("chunk %d invalid WAV", i)
		}
	}
}

func TestComputeRMSRemovesDC(t *testing.T) {
	// Constant DC offset should yield 0 AC RMS
	dc := []float32{0.25, 0.25, 0.25, 0.25}
	if got := ComputeRMS(dc); got != 0 {
		t.Fatalf("expected 0 RMS for pure DC offset, got %f", got)
	}

	// Symmetric square wave +/-0.5 should yield 0.5 RMS
	sq := []float32{0.5, -0.5, 0.5, -0.5}
	if got := ComputeRMS(sq); got < 0.49 || got > 0.51 {
		t.Fatalf("expected ~0.5 RMS, got %f", got)
	}
}

func TestRecorderStopAndCloseIdempotent(t *testing.T) {
	r := &Recorder{}
	r.Stop()
	r.Stop()
	r.Close()
	r.Close()
}
