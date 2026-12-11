package transcribe

import (
	"context"
	"fmt"
	"regexp"
	"strconv"
	"strings"
	"time"

	"echomind/internal/audio"
	"echomind/internal/config"
)

// TranscribeOptions controls AI transcription behavior and Gemini speech features.
type TranscribeOptions struct {
	Mode             string   // "smart" or "verbatim"
	Diarization      bool     // separate speakers (Speaker 1, Speaker 2, ...)
	Timestamps       bool     // include [MM:SS] timestamps
	TranslateTo      string   // optional target language
	CustomVocabulary []string // domain terms / names to bias recognition
	CustomPrompt     string   // optional extra user prompt
}

// OptionsFromConfig constructs TranscribeOptions from saved user config and optional custom prompt.
func OptionsFromConfig(cfg config.Config, customPrompt string) TranscribeOptions {
	mode := strings.ToLower(strings.TrimSpace(cfg.TranscriptionMode))
	if mode != "verbatim" {
		mode = "smart"
	}
	return TranscribeOptions{
		Mode:             mode,
		Diarization:      cfg.SpeakerDiarization,
		Timestamps:       cfg.IncludeTimestamps,
		TranslateTo:      strings.TrimSpace(cfg.TranslateTo),
		CustomVocabulary: config.ParseVocabulary(cfg.CustomVocabulary),
		CustomPrompt:     strings.TrimSpace(customPrompt),
	}
}

// BuildPrompt renders a clear instruction prompt for multimodal / prompt-aware models.
func BuildPrompt(opts TranscribeOptions) string {
	var parts []string

	if opts.TranslateTo != "" {
		parts = append(parts, fmt.Sprintf("Listen to the spoken audio and produce an accurate written transcript translated into %s.", opts.TranslateTo))
	} else if opts.Mode == "verbatim" {
		parts = append(parts, "Transcribe the spoken audio verbatim word-for-word, keeping exact phrasing, filler words, and natural speech patterns.")
	} else {
		parts = append(parts, "Transcribe the spoken audio accurately with natural punctuation, paragraph breaks, and clean formatting (remove filler words like 'um' or 'uh').")
	}

	if opts.Diarization {
		parts = append(parts, "Identify different speakers and label each speaker turn on a new line as 'Speaker 1:', 'Speaker 2:', etc.")
	}
	if opts.Timestamps {
		parts = append(parts, "Prefix each speaker turn or segment with its start timestamp in [MM:SS] format (or [HH:MM:SS] if 1 hour or longer).")
	}
	if len(opts.CustomVocabulary) > 0 {
		parts = append(parts, "Pay special attention to spelling these domain terms, acronyms, or names accurately: "+strings.Join(opts.CustomVocabulary, ", ")+".")
	}
	if opts.CustomPrompt != "" {
		parts = append(parts, "Additional instructions: "+opts.CustomPrompt)
	}

	parts = append(parts, "Return only the transcript text, without any preamble, commentary, or markdown code fences.")
	return strings.Join(parts, " ")
}

// BatchResult holds the merged result of transcribing one or more audio batches.
type BatchResult struct {
	Text         string
	BatchCount   int
	Provider     string
	Model        string
	LanguageCode string
}

// TranscribeBatches sends audio chunks sequentially (avoiding API duration limits like 15m),
// offsets timestamps per chunk when Timestamps is enabled, and stitches all batches cleanly.
func TranscribeBatches(
	ctx context.Context,
	tr Transcriber,
	chunks []audio.AudioChunk,
	opts TranscribeOptions,
	onProgress func(batchNum, totalBatches int),
) (BatchResult, error) {
	if len(chunks) == 0 {
		return BatchResult{}, fmt.Errorf("no audio chunks to transcribe")
	}

	var outputs []string
	usedModel := tr.Model()
	lang := ""

	for i, chunk := range chunks {
		if onProgress != nil {
			onProgress(i+1, len(chunks))
		}

		res, err := tr.TranscribeWithOptions(ctx, chunk.Data, chunk.MimeType, opts)
		if err != nil {
			if len(chunks) > 1 {
				return BatchResult{}, fmt.Errorf("batch %d/%d failed: %w", i+1, len(chunks), err)
			}
			return BatchResult{}, err
		}

		if res.Model != "" {
			usedModel = res.Model
		}
		if lang == "" && res.LanguageCode != "" {
			lang = res.LanguageCode
		}

		text := strings.TrimSpace(res.Text)
		if text == "" {
			continue
		}
		if opts.Timestamps && chunk.Offset > 0 {
			text = ShiftTimestamps(text, chunk.Offset)
		}
		outputs = append(outputs, text)
	}

	merged := strings.TrimSpace(strings.Join(outputs, "\n\n"))
	if merged == "" {
		return BatchResult{}, fmt.Errorf("no speech detected in audio")
	}

	return BatchResult{
		Text:         merged,
		BatchCount:   len(chunks),
		Provider:     tr.Name(),
		Model:        usedModel,
		LanguageCode: lang,
	}, nil
}

var timestampRe = regexp.MustCompile(`\[(\d{1,2}):(\d{2})(?::(\d{2}))?\]`)

// ShiftTimestamps adds offset to every [MM:SS] or [HH:MM:SS] timestamp in text.
func ShiftTimestamps(text string, offset time.Duration) string {
	if offset <= 0 {
		return text
	}
	offsetSecs := int(offset.Round(time.Second).Seconds())
	if offsetSecs <= 0 {
		return text
	}

	return timestampRe.ReplaceAllStringFunc(text, func(match string) string {
		sub := timestampRe.FindStringSubmatch(match)
		if len(sub) < 3 {
			return match
		}
		var totalSecs int
		if sub[3] != "" {
			// HH:MM:SS
			h, _ := strconv.Atoi(sub[1])
			m, _ := strconv.Atoi(sub[2])
			s, _ := strconv.Atoi(sub[3])
			totalSecs = h*3600 + m*60 + s
		} else {
			// MM:SS
			m, _ := strconv.Atoi(sub[1])
			s, _ := strconv.Atoi(sub[2])
			totalSecs = m*60 + s
		}
		totalSecs += offsetSecs
		if totalSecs >= 3600 {
			h := totalSecs / 3600
			m := (totalSecs % 3600) / 60
			s := totalSecs % 60
			return fmt.Sprintf("[%02d:%02d:%02d]", h, m, s)
		}
		m := totalSecs / 60
		s := totalSecs % 60
		return fmt.Sprintf("[%02d:%02d]", m, s)
	})
}
