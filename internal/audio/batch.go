package audio

import (
	"bytes"
	"encoding/binary"
	"errors"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"sort"
	"strings"
	"time"

	"github.com/go-audio/audio"
	"github.com/go-audio/wav"
)

// AudioChunk represents one batch of audio to send to an AI transcription API.
type AudioChunk struct {
	Data     []byte
	MimeType string
	Offset   time.Duration
	Duration time.Duration
}

// EncodeWAVBatches splits the recorded audio into batches of at most maxChunkDuration,
// downsampling the transcription copy to 16 kHz mono WAV when sampleRate > 16 kHz
// to minimize upload size while leaving saved recordings untouched.
func (r *Recorder) EncodeWAVBatches(maxChunkDuration time.Duration) ([]AudioChunk, error) {
	r.mu.Lock()
	samples := make([]float32, len(r.samples))
	copy(samples, r.samples)
	sampleRate := r.sampleRate
	r.mu.Unlock()

	return SplitSamplesToWAVBatches(samples, sampleRate, maxChunkDuration)
}

// SplitSamplesToWAVBatches splits mono float32 samples into WAV batches of at most maxChunkDuration.
func SplitSamplesToWAVBatches(samples []float32, sampleRate uint32, maxChunkDuration time.Duration) ([]AudioChunk, error) {
	if len(samples) == 0 {
		return nil, errors.New("no audio samples to encode")
	}
	if sampleRate == 0 {
		sampleRate = 44100
	}

	// Downsample copy to 16 kHz for efficient speech-to-text payloads.
	targetRate := sampleRate
	workSamples := samples
	if sampleRate > 16000 {
		targetRate = 16000
		workSamples = downsampleLinear(samples, sampleRate, targetRate)
	}

	if maxChunkDuration <= 0 {
		maxChunkDuration = 10 * time.Minute
	}

	maxSamplesPerChunk := int(maxChunkDuration.Seconds() * float64(targetRate))
	if maxSamplesPerChunk <= 0 || maxSamplesPerChunk >= len(workSamples) {
		wavBytes, err := EncodeWAVSamples(workSamples, targetRate)
		if err != nil {
			return nil, err
		}
		dur := time.Duration(float64(len(workSamples)) / float64(targetRate) * float64(time.Second))
		return []AudioChunk{{
			Data:     wavBytes,
			MimeType: "audio/wav",
			Offset:   0,
			Duration: dur,
		}}, nil
	}

	// Balance chunk lengths evenly so we never create a tiny trailing 1-2s orphan chunk
	numChunks := (len(workSamples) + maxSamplesPerChunk - 1) / maxSamplesPerChunk
	samplesPerChunk := (len(workSamples) + numChunks - 1) / numChunks

	var chunks []AudioChunk
	for start := 0; start < len(workSamples); start += samplesPerChunk {
		end := start + samplesPerChunk
		if end > len(workSamples) {
			end = len(workSamples)
		}
		wavBytes, err := EncodeWAVSamples(workSamples[start:end], targetRate)
		if err != nil {
			return nil, err
		}
		offset := time.Duration(float64(start) / float64(targetRate) * float64(time.Second))
		dur := time.Duration(float64(end-start) / float64(targetRate) * float64(time.Second))
		chunks = append(chunks, AudioChunk{
			Data:     wavBytes,
			MimeType: "audio/wav",
			Offset:   offset,
			Duration: dur,
		})
	}
	return chunks, nil
}

// SplitAudioFile reads an audio file and splits it into batches of at most maxChunkDuration.
// WAV files are split natively in Go; other formats use ffmpeg if available, or fall back to single-file upload.
func SplitAudioFile(path string, mimeType string, maxChunkDuration time.Duration) ([]AudioChunk, error) {
	if maxChunkDuration <= 0 {
		maxChunkDuration = 10 * time.Minute
	}

	ext := strings.ToLower(filepath.Ext(path))
	wavContent := ext == ".wav" || isWAVFile(path)
	if wavContent {
		chunks, err := splitWAVFile(path, maxChunkDuration)
		if err == nil && len(chunks) > 0 {
			return chunks, nil
		}
	}

	// For non-WAV files (mp3, flac, ogg, m4a), try splitting with ffmpeg if installed
	if _, err := exec.LookPath("ffmpeg"); err == nil && !wavContent {
		chunks, splitErr := splitWithFFmpeg(path, maxChunkDuration)
		if splitErr == nil && len(chunks) > 0 {
			return chunks, nil
		}
	}

	data, err := os.ReadFile(path)
	if err != nil {
		return nil, fmt.Errorf("reading audio file %s: %w", path, err)
	}
	if len(data) == 0 {
		return nil, fmt.Errorf("audio file %s is empty", path)
	}
	return []AudioChunk{{
		Data:     data,
		MimeType: mimeType,
		Offset:   0,
	}}, nil
}

func splitWAVFile(path string, maxChunkDuration time.Duration) ([]AudioChunk, error) {
	f, err := os.Open(path)
	if err != nil {
		return nil, err
	}
	defer f.Close()

	dec := wav.NewDecoder(f)
	if !dec.IsValidFile() {
		return nil, errors.New("invalid wav file")
	}

	dur, err := dec.Duration()
	if err != nil {
		return nil, err
	}
	if dur <= maxChunkDuration {
		data, err := os.ReadFile(path)
		if err != nil {
			return nil, err
		}
		return []AudioChunk{{
			Data:     data,
			MimeType: "audio/wav",
			Offset:   0,
			Duration: dur,
		}}, nil
	}

	pcmBuf, err := dec.FullPCMBuffer()
	if err != nil {
		return nil, err
	}
	if pcmBuf == nil || len(pcmBuf.Data) == 0 {
		return nil, errors.New("empty wav pcm buffer")
	}

	sampleRate := pcmBuf.Format.SampleRate
	numCh := pcmBuf.Format.NumChannels
	if sampleRate <= 0 {
		sampleRate = 44100
	}
	if numCh <= 0 {
		numCh = 1
	}

	// Mix down to mono float32 and reuse SplitSamplesToWAVBatches
	frames := len(pcmBuf.Data) / numCh
	mono := make([]float32, frames)
	bitDepth := dec.BitDepth
	if bitDepth == 0 {
		bitDepth = 16
	}
	scale := float32(int64(1) << (bitDepth - 1))
	for i := 0; i < frames; i++ {
		var sum float32
		for ch := 0; ch < numCh; ch++ {
			sum += float32(pcmBuf.Data[i*numCh+ch]) / scale
		}
		mono[i] = sum / float32(numCh)
	}

	return SplitSamplesToWAVBatches(mono, uint32(sampleRate), maxChunkDuration)
}

func splitWithFFmpeg(path string, maxChunkDuration time.Duration) ([]AudioChunk, error) {
	tmpDir, err := os.MkdirTemp("", "echomind-chunks-*")
	if err != nil {
		return nil, err
	}
	defer os.RemoveAll(tmpDir)

	segSec := int(maxChunkDuration.Seconds())
	if segSec < 60 {
		segSec = 60
	}
	outPattern := filepath.Join(tmpDir, "chunk_%04d.wav")
	cmd := exec.Command("ffmpeg",
		"-v", "error",
		"-i", path,
		"-f", "segment",
		"-segment_time", fmt.Sprintf("%d", segSec),
		"-ac", "1",
		"-ar", "16000",
		"-c:a", "pcm_s16le",
		outPattern,
	)
	if err := cmd.Run(); err != nil {
		return nil, err
	}

	matches, err := filepath.Glob(filepath.Join(tmpDir, "chunk_*.wav"))
	if err != nil || len(matches) == 0 {
		return nil, errors.New("no chunks generated")
	}
	sort.Strings(matches)

	var chunks []AudioChunk
	var offset time.Duration
	for _, chunkPath := range matches {
		data, err := os.ReadFile(chunkPath)
		if err != nil {
			return nil, err
		}
		chunkDur := wavBytesDuration(data)
		chunks = append(chunks, AudioChunk{
			Data:     data,
			MimeType: "audio/wav",
			Offset:   offset,
			Duration: chunkDur,
		})
		offset += chunkDur
	}
	return chunks, nil
}

func wavBytesDuration(data []byte) time.Duration {
	if len(data) < 44 {
		return 0
	}
	byteRate := binary.LittleEndian.Uint32(data[28:32])
	if byteRate == 0 {
		return 0
	}
	dataSize := len(data) - 44
	return time.Duration(float64(dataSize)/float64(byteRate)) * time.Second
}

func isWAVFile(path string) bool {
	f, err := os.Open(path)
	if err != nil {
		return false
	}
	defer f.Close()
	var hdr [12]byte
	n, err := f.Read(hdr[:])
	if err != nil || n < 12 {
		return false
	}
	return bytes.Equal(hdr[0:4], []byte("RIFF")) && bytes.Equal(hdr[8:12], []byte("WAVE"))
}

func downsampleLinear(samples []float32, srcRate, dstRate uint32) []float32 {
	if dstRate >= srcRate || len(samples) == 0 {
		return samples
	}
	ratio := float64(srcRate) / float64(dstRate)
	outLen := int(float64(len(samples)) / ratio)
	if outLen <= 0 {
		return samples
	}
	out := make([]float32, outLen)
	for i := 0; i < outLen; i++ {
		pos := float64(i) * ratio
		idx := int(pos)
		if idx >= len(samples)-1 {
			out[i] = samples[len(samples)-1]
			continue
		}
		frac := float32(pos - float64(idx))
		out[i] = samples[idx]*(1-frac) + samples[idx+1]*frac
	}
	return out
}

// Keep unused import check satisfied if audio package is referenced cleanly
var _ = (*audio.IntBuffer)(nil)
var _ = (*bytes.Buffer)(nil)
