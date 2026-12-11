package cmd

import (
	"context"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"time"

	"echomind/internal/config"
	"echomind/internal/transcribe"
	"echomind/internal/ui"

	tea "github.com/charmbracelet/bubbletea"
	"github.com/spf13/cobra"
)

var (
	transcriptFile         string
	transcriptProvider     string
	transcriptModel        string
	transcriptPrompt       string
	transcriptOut          string
	transcriptPlain        bool
	transcriptDiarize      bool
	transcriptTimestamps   bool
	transcriptMode         string
	transcriptTranslate    string
	transcriptVocab        string
	transcriptBatchMinutes int
)

var transcriptCmd = &cobra.Command{
	Use:     "transcript [audio-file]",
	Aliases: []string{"transcribe"},
	Short:   "Record voice and transcribe with AI, or transcribe an audio file",
	Long: `Start a recording session and automatically transcribe it using AI (Gemini, OpenAI, or Groq),
then review, apply AI features (speaker diarization, timestamps, summary, translation),
copy to clipboard, or save the transcript (and optionally the audio).

Long recordings are automatically split into batches (default 10 min, max 15 min) so you
never hit API duration limits. If an audio file path is provided as an argument or via
--file, EchoMind transcribes that file directly.`,
	Args: cobra.MaximumNArgs(1),
	Run: func(cmd *cobra.Command, args []string) {
		cfg, err := config.Load()
		if err != nil {
			fmt.Printf("Error loading config: %v\n", err)
			os.Exit(1)
		}

		if transcriptProvider != "" {
			cfg.AIProvider = transcriptProvider
			if transcriptModel == "" {
				cfg.AIModel = config.DefaultModelForProvider(cfg.AIProvider)
			}
		}
		if transcriptModel != "" {
			cfg.AIModel = transcriptModel
		}
		if cmd.Flags().Changed("diarize") {
			cfg.SpeakerDiarization = transcriptDiarize
		}
		if cmd.Flags().Changed("timestamps") {
			cfg.IncludeTimestamps = transcriptTimestamps
		}
		if transcriptMode != "" {
			cfg.TranscriptionMode = transcriptMode
		}
		if transcriptTranslate != "" {
			cfg.TranslateTo = transcriptTranslate
		}
		if transcriptVocab != "" {
			cfg.CustomVocabulary = transcriptVocab
		}
		if transcriptBatchMinutes > 0 {
			if transcriptBatchMinutes > 15 {
				transcriptBatchMinutes = 15
			}
			cfg.BatchMinutes = transcriptBatchMinutes
		}

		audioFile := transcriptFile
		if audioFile == "" && len(args) == 1 {
			audioFile = args[0]
		}

		if audioFile != "" && (transcriptOut != "" || transcriptPlain) {
			runHeadlessTranscript(cfg, config.ExpandPath(audioFile), transcriptPrompt, config.ExpandPath(transcriptOut), transcriptPlain)
			return
		}

		var model tea.Model
		if audioFile != "" {
			audioPath := config.ExpandPath(audioFile)
			if _, err := os.Stat(audioPath); err != nil {
				fmt.Printf("Error accessing audio file %q: %v\n", audioPath, err)
				os.Exit(1)
			}
			model = ui.InitialFileTranscriptModel(cfg, audioPath, transcriptPrompt)
		} else {
			checkRecovery(cfg)
			model = ui.InitialTranscriptModel(cfg, transcriptPrompt)
		}

		p := tea.NewProgram(model)
		if _, err := p.Run(); err != nil {
			fmt.Printf("Error running transcript UI: %v\n", err)
			os.Exit(1)
		}
	},
}

func runHeadlessTranscript(cfg config.Config, audioPath, prompt, outPath string, plain bool) {
	tr, err := transcribe.New(cfg)
	if err != nil {
		fmt.Fprintf(os.Stderr, "Error initializing transcriber: %v\n", err)
		os.Exit(1)
	}

	batchMinutes := cfg.BatchMinutes
	if batchMinutes <= 0 {
		batchMinutes = 10
	}
	maxBatch := time.Duration(batchMinutes) * time.Minute
	opts := transcribe.OptionsFromConfig(cfg, prompt)

	ctx, cancel := context.WithTimeout(context.Background(), 15*time.Minute)
	defer cancel()

	res, err := transcribe.TranscribeFileWithOptions(ctx, tr, audioPath, maxBatch, opts, nil)
	if err != nil {
		fmt.Fprintf(os.Stderr, "Transcription failed: %v\n", err)
		os.Exit(1)
	}

	if outPath != "" {
		if dir := filepath.Dir(outPath); dir != "" && dir != "." {
			if err := os.MkdirAll(dir, 0755); err != nil {
				fmt.Fprintf(os.Stderr, "Error creating output directory: %v\n", err)
				os.Exit(1)
			}
		}
		if err := os.WriteFile(outPath, []byte(strings.TrimSpace(res.Text)+"\n"), 0644); err != nil {
			fmt.Fprintf(os.Stderr, "Error writing transcript: %v\n", err)
			os.Exit(1)
		}
		_ = config.AddToHistory(config.HistoryEntry{
			Timestamp:      time.Now(),
			FileName:       filepath.Base(outPath),
			FilePath:       outPath,
			Format:         strings.TrimPrefix(filepath.Ext(outPath), "."),
			Type:           "transcript",
			TranscriptPath: outPath,
		})
		if !plain {
			fmt.Println(ui.InfoStyle.Render(fmt.Sprintf("Transcript saved to %s", outPath)))
			return
		}
	}

	fmt.Println(res.Text)
}

func init() {
	transcriptCmd.Flags().StringVarP(&transcriptFile, "file", "f", "", "Audio file to transcribe instead of recording")
	transcriptCmd.Flags().StringVarP(&transcriptProvider, "provider", "p", "", "AI provider override (gemini, openai, groq)")
	transcriptCmd.Flags().StringVarP(&transcriptModel, "model", "m", "", "AI model override (e.g. gemini-transcribe-1, gemini-3.5-transcribe, whisper-1)")
	transcriptCmd.Flags().StringVar(&transcriptPrompt, "prompt", "", "Optional custom transcription instructions")
	transcriptCmd.Flags().StringVarP(&transcriptOut, "out", "o", "", "Save transcript directly to file (with audio file)")
	transcriptCmd.Flags().BoolVar(&transcriptPlain, "plain", false, "Print transcript to stdout without TUI (with audio file)")
	transcriptCmd.Flags().BoolVar(&transcriptDiarize, "diarize", false, "Identify and label separate speakers (Speaker 1, Speaker 2, ...)")
	transcriptCmd.Flags().BoolVar(&transcriptTimestamps, "timestamps", false, "Include [MM:SS] timestamps in transcript")
	transcriptCmd.Flags().StringVar(&transcriptMode, "mode", "", "Transcription mode: smart (clean) or verbatim (exact)")
	transcriptCmd.Flags().StringVar(&transcriptTranslate, "translate", "", "Translate speech into target language (e.g. English, Hindi)")
	transcriptCmd.Flags().StringVar(&transcriptVocab, "vocab", "", "Comma-separated custom vocabulary terms/names")
	transcriptCmd.Flags().IntVar(&transcriptBatchMinutes, "batch-minutes", 0, "Split long audio into N-minute batches (1-15, default 10)")
	rootCmd.AddCommand(transcriptCmd)
}
