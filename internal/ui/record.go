package ui

import (
	"context"
	"fmt"
	"math"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strings"
	"time"

	"echomind/internal/audio"
	"echomind/internal/config"
	"echomind/internal/transcribe"

	"github.com/charmbracelet/bubbles/progress"
	"github.com/charmbracelet/bubbles/spinner"
	"github.com/charmbracelet/bubbles/textinput"
	"github.com/charmbracelet/bubbles/viewport"
	tea "github.com/charmbracelet/bubbletea"
	"github.com/charmbracelet/lipgloss"
)

type SessionState int

const (
	StateStarting SessionState = iota
	StateRecording
	StatePostRecordChoice
	StateSaving
	StateTranscribing
	StateTranscriptError
	StateTranscriptReview
	StateTranscriptFeatures
	StateSavingTranscript
	StateSavingInProgress
	StateFinished
)

type RecordMode int

const (
	ModeRecord RecordMode = iota
	ModeTranscript
	ModeFileTranscript
)

type RecordModel struct {
	mode       RecordMode
	state      SessionState
	config     config.Config
	progress   progress.Model
	spinner    spinner.Model
	viewport   viewport.Model
	waveform   []float64
	noiseFloor float64
	peakLevel  float64
	startTime  time.Time
	pausedTime time.Duration
	pauseStart time.Time
	isPaused   bool
	recordedAt time.Duration
	tickCount  int
	blink      bool
	recorder   *audio.Recorder
	err        error
	width      int
	height     int

	// Audio save state
	fileName      string
	filePath      string
	audioSaved    bool
	fileNameInput textinput.Model
	formats       []string
	formatIndex   int
	dirInput      textinput.Model
	focusIndex    int

	// Post-record choice menu (ModeRecord)
	choiceIndex int

	// Transcription state
	sourceAudioPath              string
	prompt                       string
	transcript                   string
	usedProvider                 string
	usedModel                    string
	transcribeErr                error
	transcribeAfterSave          bool
	returnToReviewAfterAudioSave bool
	saveAudioWithTranscript      bool
	transcriptSaved              bool
	transcriptFileName           string
	transcriptPath               string
	transcriptFileNameInput      textinput.Model
	transcriptFormats            []string
	transcriptFormatIndex        int
	reviewStatusMsg              string
	discarded                    bool

	// Batching, metadata & post-transcription AI feature picker
	batchCount         int
	batchCurrent       int
	batchTotal         int
	languageCode       string
	transcribeStatus   string
	progressCh         chan batchProgressMsg
	originalTranscript string

	featIndex       int
	featDiarization bool
	featTimestamps  bool
	featModeIdx     int
	featTranslateIn textinput.Model
}

type savedMsg struct {
	err error
}

type tickMsg time.Time

type batchProgressMsg struct {
	current int
	total   int
}

type transcriptResultMsg struct {
	text         string
	provider     string
	model        string
	batchCount   int
	languageCode string
	err          error
}

type postProcessResultMsg struct {
	text   string
	action string
	err    error
}

func InitialRecordModel(cfg config.Config) RecordModel {
	return newSessionModel(cfg, ModeRecord, "", "")
}

func InitialTranscriptModel(cfg config.Config, prompt string) RecordModel {
	return newSessionModel(cfg, ModeTranscript, "", prompt)
}

func InitialFileTranscriptModel(cfg config.Config, audioPath string, prompt string) RecordModel {
	m := newSessionModel(cfg, ModeFileTranscript, audioPath, prompt)
	m.state = StateTranscribing
	return m
}

func newSessionModel(cfg config.Config, mode RecordMode, sourcePath string, prompt string) RecordModel {
	p := progress.New(progress.WithDefaultGradient())

	sp := spinner.New()
	sp.Spinner = spinner.Dot
	sp.Style = lipgloss.NewStyle().Foreground(MainColor)

	vp := viewport.New(74, 12)

	var rec *audio.Recorder
	var recErr error
	if mode != ModeFileTranscript {
		sampleRate := uint32(44100)
		switch cfg.DefaultQuality {
		case "low":
			sampleRate = 22050
		case "medium":
			sampleRate = 44100
		case "high":
			sampleRate = 48000
		}
		configDir, _ := config.GetConfigDir()
		rec, recErr = audio.NewRecorder(sampleRate, configDir)
	}

	nowStr := time.Now().Format("2006-01-02_15-04-05")

	fni := textinput.New()
	fni.Placeholder = "Enter audio file name..."
	fni.SetValue(fmt.Sprintf("recording_%s", nowStr))

	tfni := textinput.New()
	tfni.Placeholder = "Enter transcript file name..."
	if sourcePath != "" {
		base := strings.TrimSuffix(filepath.Base(sourcePath), filepath.Ext(sourcePath))
		tfni.SetValue(base + "_transcript")
	} else {
		tfni.SetValue(fmt.Sprintf("transcript_%s", nowStr))
	}

	formats := []string{"wav", "mp3", "flac"}
	formatIndex := 0
	for i, f := range formats {
		if strings.EqualFold(f, cfg.DefaultFormat) {
			formatIndex = i
			break
		}
	}

	di := textinput.New()
	di.Placeholder = defaultDirectoryPlaceholder()
	if sourcePath != "" {
		di.SetValue(filepath.Dir(sourcePath))
	} else {
		di.SetValue(cfg.DefaultDirectory)
	}

	ftIn := textinput.New()
	ftIn.Placeholder = "Optional (e.g. English, Hindi, Spanish)"
	ftIn.SetValue(cfg.TranslateTo)

	featModeIdx := 0
	if strings.EqualFold(cfg.TranscriptionMode, "verbatim") {
		featModeIdx = 1
	}

	return RecordModel{
		mode:                    mode,
		state:                   StateStarting,
		config:                  cfg,
		progress:                p,
		spinner:                 sp,
		viewport:                vp,
		waveform:                make([]float64, 70),
		noiseFloor:              0.005,
		peakLevel:               0.08,
		recorder:                rec,
		err:                     recErr,
		fileNameInput:           fni,
		formats:                 formats,
		formatIndex:             formatIndex,
		dirInput:                di,
		sourceAudioPath:         sourcePath,
		prompt:                  prompt,
		transcriptFileNameInput: tfni,
		transcriptFormats:       []string{"txt", "md"},
		transcriptFormatIndex:   0,
		progressCh:              make(chan batchProgressMsg, 16),
		featDiarization:         cfg.SpeakerDiarization,
		featTimestamps:          cfg.IncludeTimestamps,
		featModeIdx:             featModeIdx,
		featTranslateIn:         ftIn,
		width:                   88,
		height:                  26,
	}
}

func tick() tea.Cmd {
	return tea.Tick(time.Millisecond*100, func(t time.Time) tea.Msg {
		return tickMsg(t)
	})
}

func (m RecordModel) Init() tea.Cmd {
	if m.mode == ModeFileTranscript {
		return m.beginTranscription()
	}
	return tick()
}

func waitForBatchProgress(ch <-chan batchProgressMsg) tea.Cmd {
	return func() tea.Msg {
		msg, ok := <-ch
		if !ok {
			return nil
		}
		return msg
	}
}

func (m RecordModel) beginTranscription() tea.Cmd {
	return tea.Batch(
		m.spinner.Tick,
		m.startTranscriptionCmd(),
		waitForBatchProgress(m.progressCh),
	)
}

func (m RecordModel) startTranscriptionCmd() tea.Cmd {
	cfg := m.config
	rec := m.recorder
	srcPath := m.sourceAudioPath
	prompt := m.prompt
	progCh := m.progressCh

	return func() tea.Msg {
		t, err := transcribe.New(cfg)
		if err != nil {
			return transcriptResultMsg{err: err}
		}

		batchMinutes := cfg.BatchMinutes
		if batchMinutes <= 0 {
			batchMinutes = 10
		}
		maxBatch := time.Duration(batchMinutes) * time.Minute
		opts := transcribe.OptionsFromConfig(cfg, prompt)

		var chunks []audio.AudioChunk
		if srcPath != "" {
			chunks, err = audio.SplitAudioFile(srcPath, transcribe.DetectMimeType(srcPath), maxBatch)
		} else if rec != nil {
			chunks, err = rec.EncodeWAVBatches(maxBatch)
		} else {
			return transcriptResultMsg{err: fmt.Errorf("no audio source available to transcribe")}
		}
		if err != nil {
			return transcriptResultMsg{provider: t.Name(), model: t.Model(), err: err}
		}

		timeout := time.Duration(len(chunks)) * 3 * time.Minute
		if timeout < 3*time.Minute {
			timeout = 3 * time.Minute
		}
		ctx, cancel := context.WithTimeout(context.Background(), timeout)
		defer cancel()

		onProgress := func(batchNum, totalBatches int) {
			if progCh == nil {
				return
			}
			select {
			case progCh <- batchProgressMsg{current: batchNum, total: totalBatches}:
			default:
			}
		}

		res, err := transcribe.TranscribeBatches(ctx, t, chunks, opts, onProgress)
		if err != nil {
			return transcriptResultMsg{provider: t.Name(), model: t.Model(), err: err}
		}

		return transcriptResultMsg{
			text:         res.Text,
			provider:     res.Provider,
			model:        res.Model,
			batchCount:   res.BatchCount,
			languageCode: res.LanguageCode,
		}
	}
}

func (m RecordModel) startPostProcessCmd(action string) tea.Cmd {
	cfg := m.config
	text := m.transcript
	targetLang := strings.TrimSpace(m.featTranslateIn.Value())

	return func() tea.Msg {
		ctx, cancel := context.WithTimeout(context.Background(), 2*time.Minute)
		defer cancel()
		out, err := transcribe.ProcessTranscript(ctx, cfg, action, targetLang, text)
		return postProcessResultMsg{
			text:   out,
			action: action,
			err:    err,
		}
	}
}

func (m RecordModel) savingTranscriptFieldCount() int {
	if m.saveAudioWithTranscript {
		return 4
	}
	if m.audioSaved {
		return 2
	}
	return 3
}

func (m RecordModel) savingTranscriptFormatIdx() int {
	if m.saveAudioWithTranscript {
		return 2
	}
	return 1
}

func (m RecordModel) isTextInputFocused() bool {
	if m.state == StateSaving {
		return m.focusIndex == 0 || m.focusIndex == 2
	}
	if m.state == StateSavingTranscript {
		if m.saveAudioWithTranscript {
			return m.focusIndex == 0 || m.focusIndex == 1 || m.focusIndex == 3
		}
		if m.audioSaved {
			return m.focusIndex == 0
		}
		return m.focusIndex == 0 || m.focusIndex == 2
	}
	if m.state == StateTranscriptFeatures && m.featIndex == 3 {
		return true
	}
	return false
}

func (m *RecordModel) cleanupRecorder() {
	if m.recorder != nil {
		m.recorder.Stop()
		m.recorder.Close()
		m.recorder = nil
	}
}

func (m RecordModel) Update(msg tea.Msg) (tea.Model, tea.Cmd) {
	switch msg := msg.(type) {
	case tea.WindowSizeMsg:
		m.width = msg.Width
		m.height = msg.Height
		vpW := msg.Width - 10
		if vpW < 36 {
			vpW = 36
		}
		if vpW > 100 {
			vpW = 100
		}
		vpH := msg.Height - 14
		if vpH < 6 {
			vpH = 6
		}
		if vpH > 20 {
			vpH = 20
		}
		m.viewport.Width = vpW
		m.viewport.Height = vpH
		if m.transcript != "" {
			m.viewport.SetContent(wrapText(m.transcript, vpW))
		}
		return m, nil

	case batchProgressMsg:
		if m.state == StateTranscribing {
			m.batchCurrent = msg.current
			m.batchTotal = msg.total
			return m, waitForBatchProgress(m.progressCh)
		}
		return m, nil

	case transcriptResultMsg:
		if m.state != StateTranscribing {
			return m, nil
		}
		m.usedProvider = msg.provider
		m.usedModel = msg.model
		m.batchCount = msg.batchCount
		m.languageCode = msg.languageCode
		m.batchCurrent = 0
		m.batchTotal = 0
		m.transcribeStatus = ""
		if msg.err != nil {
			m.transcribeErr = msg.err
			m.state = StateTranscriptError
			return m, nil
		}
		m.transcript = msg.text
		m.originalTranscript = ""
		m.transcribeErr = nil
		m.reviewStatusMsg = ""
		vpW := m.viewport.Width
		if vpW <= 0 {
			vpW = 74
		}
		m.viewport.SetContent(wrapText(m.transcript, vpW))
		m.viewport.GotoTop()
		m.state = StateTranscriptReview
		return m, nil

	case postProcessResultMsg:
		if m.state != StateTranscribing {
			return m, nil
		}
		m.transcribeStatus = ""
		if msg.err != nil {
			m.reviewStatusMsg = fmt.Sprintf("⚠ %s failed: %v", msg.action, msg.err)
			m.state = StateTranscriptReview
			return m, nil
		}
		if m.originalTranscript == "" {
			m.originalTranscript = m.transcript
		}
		m.transcript = msg.text
		m.reviewStatusMsg = fmt.Sprintf("✨ Applied %s (press 'z' to restore original)", msg.action)
		vpW := m.viewport.Width
		if vpW <= 0 {
			vpW = 74
		}
		m.viewport.SetContent(wrapText(m.transcript, vpW))
		m.viewport.GotoTop()
		m.state = StateTranscriptReview
		return m, nil

	case spinner.TickMsg:
		if m.state == StateTranscribing {
			var cmd tea.Cmd
			m.spinner, cmd = m.spinner.Update(msg)
			return m, cmd
		}

	case tea.KeyMsg:
		switch msg.String() {
		case "p":
			if m.state == StateRecording {
				m.isPaused = !m.isPaused
				if m.recorder != nil {
					m.recorder.TogglePause()
				}
				if m.isPaused {
					m.pauseStart = time.Now()
				} else {
					m.pausedTime += time.Since(m.pauseStart)
				}
				return m, nil
			}
		case "ctrl+c":
			m.cleanupRecorder()
			return m, tea.Quit

		case "q":
			if !m.isTextInputFocused() {
				if m.recorder != nil && !m.audioSaved {
					m.recorder.ClearRecovery()
				}
				m.cleanupRecorder()
				return m, tea.Quit
			}

		case "c", "esc":
			if m.state == StateRecording {
				if m.recorder != nil {
					m.recorder.Stop()
					m.recorder.ClearRecovery()
					m.recorder.Close()
				}
				return m, tea.Quit
			}
			if msg.String() == "esc" {
				if m.state == StateTranscriptFeatures {
					m.featTranslateIn.Blur()
					m.state = StateTranscriptReview
					return m, nil
				}
				if m.state == StateSavingTranscript && m.transcript != "" {
					m.saveAudioWithTranscript = false
					m.state = StateTranscriptReview
					return m, nil
				}
				if m.state == StateSaving && m.returnToReviewAfterAudioSave {
					m.returnToReviewAfterAudioSave = false
					m.state = StateTranscriptReview
					return m, nil
				}
				if m.state == StateTranscriptReview || m.state == StatePostRecordChoice || m.state == StateTranscriptError {
					if m.recorder != nil && !m.audioSaved {
						m.recorder.ClearRecovery()
					}
					m.cleanupRecorder()
					return m, tea.Quit
				}
			}
			if msg.String() == "c" && (m.state == StateTranscriptReview || (m.state == StateFinished && m.transcript != "")) {
				if err := copyToClipboard(m.transcript); err != nil {
					m.reviewStatusMsg = fmt.Sprintf("⚠ %v", err)
				} else {
					m.reviewStatusMsg = "✓ Transcript copied to clipboard!"
				}
				return m, nil
			}

		case "o":
			if m.state == StateFinished {
				target := m.openTargetForFinished()
				if target != "" {
					_ = openFile(target)
				}
				return m, nil
			}

		case "t":
			if m.state == StateFinished && m.audioSaved && m.transcript == "" && m.recorder != nil {
				m.state = StateTranscribing
				m.transcribeErr = nil
				return m, m.beginTranscription()
			}

		case "f":
			if m.state == StateTranscriptReview {
				m.featIndex = 0
				m.featTranslateIn.Blur()
				m.state = StateTranscriptFeatures
				return m, nil
			}

		case "z":
			if m.state == StateTranscriptReview && m.originalTranscript != "" {
				m.transcript = m.originalTranscript
				m.originalTranscript = ""
				m.reviewStatusMsg = "✓ Restored original transcript"
				vpW := m.viewport.Width
				if vpW <= 0 {
					vpW = 74
				}
				m.viewport.SetContent(wrapText(m.transcript, vpW))
				m.viewport.GotoTop()
				return m, nil
			}

		case "s":
			if m.state == StateTranscriptReview {
				m.saveAudioWithTranscript = false
				m.focusIndex = 0
				m.state = StateSavingTranscript
				return m.updateFocus()
			}
			if m.state == StateTranscriptError && m.recorder != nil && !m.audioSaved {
				m.focusIndex = 0
				m.state = StateSaving
				return m.updateFocus()
			}

		case "b":
			if m.state == StateTranscriptReview && m.recorder != nil && !m.audioSaved {
				m.saveAudioWithTranscript = true
				m.focusIndex = 0
				m.state = StateSavingTranscript
				return m.updateFocus()
			}

		case "a":
			if m.state == StateTranscriptReview && m.recorder != nil && !m.audioSaved {
				m.returnToReviewAfterAudioSave = true
				m.focusIndex = 0
				m.state = StateSaving
				return m.updateFocus()
			}

		case "r":
			if m.state == StateTranscriptError {
				m.transcribeErr = nil
				m.state = StateTranscribing
				return m, m.beginTranscription()
			}
			if (m.state == StateFinished || m.state == StateTranscriptReview) && m.mode != ModeFileTranscript {
				m.cleanupRecorder()
				var newModel RecordModel
				if m.mode == ModeTranscript {
					newModel = InitialTranscriptModel(m.config, m.prompt)
				} else {
					newModel = InitialRecordModel(m.config)
				}
				return newModel, newModel.Init()
			}

		case "1", "2", "3", "4":
			if m.state == StatePostRecordChoice {
				idx := int(msg.String()[0] - '1')
				m.choiceIndex = idx
				return m.executePostRecordChoice()
			}

		case "j":
			if m.state == StatePostRecordChoice {
				m.choiceIndex = (m.choiceIndex + 1) % 4
				return m, nil
			}
		case "k":
			if m.state == StatePostRecordChoice {
				m.choiceIndex = (m.choiceIndex - 1 + 4) % 4
				return m, nil
			}

		case " ":
			if m.state == StateTranscriptFeatures {
				switch m.featIndex {
				case 0:
					m.featDiarization = !m.featDiarization
					return m, nil
				case 1:
					m.featTimestamps = !m.featTimestamps
					return m, nil
				case 2:
					m.featModeIdx = (m.featModeIdx + 1) % 2
					return m, nil
				}
			}

		case "enter":
			switch m.state {
			case StateRecording:
				if m.recorder != nil {
					m.recorder.Stop()
					m.recordedAt = m.recorder.Duration()
				}
				if m.recorder == nil || m.recorder.SampleCount() == 0 {
					m.err = fmt.Errorf("no audio samples captured; check your microphone")
					return m, nil
				}
				if m.mode == ModeTranscript {
					m.state = StateTranscribing
					return m, m.beginTranscription()
				}
				m.choiceIndex = 0
				m.state = StatePostRecordChoice
				return m, nil

			case StatePostRecordChoice:
				return m.executePostRecordChoice()

			case StateTranscriptError:
				m.transcribeErr = nil
				m.state = StateTranscribing
				return m, m.beginTranscription()

			case StateTranscriptReview:
				m.saveAudioWithTranscript = false
				m.focusIndex = 0
				m.state = StateSavingTranscript
				return m.updateFocus()

			case StateTranscriptFeatures:
				return m.executeFeatureAction()

			case StateSaving:
				if m.focusIndex == 2 {
					return m.saveAudioFile()
				}
				m.focusIndex++
				return m.updateFocus()

			case StateSavingTranscript:
				if m.focusIndex == m.savingTranscriptFieldCount()-1 {
					return m.saveTranscriptFile()
				}
				m.focusIndex++
				return m.updateFocus()
			}

		case "tab", "down":
			switch m.state {
			case StatePostRecordChoice:
				m.choiceIndex = (m.choiceIndex + 1) % 4
				return m, nil
			case StateTranscriptFeatures:
				m.featIndex = (m.featIndex + 1) % 7
				return m.updateFeatureFocus()
			case StateSaving:
				m.focusIndex = (m.focusIndex + 1) % 3
				return m.updateFocus()
			case StateSavingTranscript:
				n := m.savingTranscriptFieldCount()
				m.focusIndex = (m.focusIndex + 1) % n
				return m.updateFocus()
			}

		case "up", "shift+tab":
			switch m.state {
			case StatePostRecordChoice:
				m.choiceIndex = (m.choiceIndex - 1 + 4) % 4
				return m, nil
			case StateTranscriptFeatures:
				m.featIndex = (m.featIndex - 1 + 7) % 7
				return m.updateFeatureFocus()
			case StateSaving:
				m.focusIndex = (m.focusIndex - 1 + 3) % 3
				return m.updateFocus()
			case StateSavingTranscript:
				n := m.savingTranscriptFieldCount()
				m.focusIndex = (m.focusIndex - 1 + n) % n
				return m.updateFocus()
			}

		case "left", "right":
			if m.state == StateTranscriptFeatures {
				switch m.featIndex {
				case 0:
					m.featDiarization = !m.featDiarization
					return m, nil
				case 1:
					m.featTimestamps = !m.featTimestamps
					return m, nil
				case 2:
					m.featModeIdx = (m.featModeIdx + 1) % 2
					return m, nil
				}
			}
			if m.state == StateSaving && m.focusIndex == 1 {
				if msg.String() == "left" {
					m.formatIndex = (m.formatIndex - 1 + len(m.formats)) % len(m.formats)
				} else {
					m.formatIndex = (m.formatIndex + 1) % len(m.formats)
				}
				return m, nil
			}
			if m.state == StateSavingTranscript && m.focusIndex == m.savingTranscriptFormatIdx() {
				if msg.String() == "left" {
					m.transcriptFormatIndex = (m.transcriptFormatIndex - 1 + len(m.transcriptFormats)) % len(m.transcriptFormats)
				} else {
					m.transcriptFormatIndex = (m.transcriptFormatIndex + 1) % len(m.transcriptFormats)
				}
				return m, nil
			}
		}

	case savedMsg:
		if msg.err != nil {
			m.err = msg.err
			m.state = StateSaving
			return m, nil
		}
		m.state = StateFinished
		return m, nil

	case tickMsg:
		if m.state == StateStarting {
			m.tickCount++
			cmd := m.progress.SetPercent(float64(m.tickCount) / 20.0)
			if m.tickCount >= 20 {
				m.state = StateRecording
				m.startTime = time.Now()
				if m.recorder != nil {
					if err := m.recorder.Start(); err != nil {
						m.err = err
					}
				}
				return m, tick()
			}
			return m, tea.Batch(cmd, tick())
		}

		if m.state == StateRecording {
			m.tickCount++
			if !m.isPaused {
				m.blink = !m.blink

			amp := 0.0
			if m.recorder != nil {
				amp = float64(m.recorder.ConsumeAmplitude())
			}

			var norm float64
			norm, m.noiseFloor, m.peakLevel = normalizeWaveformLevel(amp, m.noiseFloor, m.peakLevel)

			for i := 0; i < len(m.waveform)-1; i++ {
				m.waveform[i] = m.waveform[i+1]
			}
			m.waveform[len(m.waveform)-1] = norm
			}

			return m, tick()
		}

	case progress.FrameMsg:
		progressModel, cmd := m.progress.Update(msg)
		m.progress = progressModel.(progress.Model)
		return m, cmd
	}

	if m.state == StateSaving {
		var cmd tea.Cmd
		if m.focusIndex == 0 {
			m.fileNameInput, cmd = m.fileNameInput.Update(msg)
		} else if m.focusIndex == 2 {
			m.dirInput, cmd = m.dirInput.Update(msg)
		}
		return m, cmd
	}

	if m.state == StateSavingTranscript {
		var cmd tea.Cmd
		if m.saveAudioWithTranscript {
			switch m.focusIndex {
			case 0:
				m.fileNameInput, cmd = m.fileNameInput.Update(msg)
			case 1:
				m.transcriptFileNameInput, cmd = m.transcriptFileNameInput.Update(msg)
			case 3:
				m.dirInput, cmd = m.dirInput.Update(msg)
			}
		} else {
			if m.focusIndex == 0 {
				m.transcriptFileNameInput, cmd = m.transcriptFileNameInput.Update(msg)
			} else if !m.audioSaved && m.focusIndex == 2 {
				m.dirInput, cmd = m.dirInput.Update(msg)
			}
		}
		return m, cmd
	}

	if m.state == StateTranscriptReview {
		var cmd tea.Cmd
		m.viewport, cmd = m.viewport.Update(msg)
		return m, cmd
	}

	if m.state == StateTranscriptFeatures && m.featIndex == 3 {
		var cmd tea.Cmd
		m.featTranslateIn, cmd = m.featTranslateIn.Update(msg)
		return m, cmd
	}

	return m, nil
}

func (m RecordModel) updateFeatureFocus() (tea.Model, tea.Cmd) {
	if m.featIndex == 3 {
		return m, m.featTranslateIn.Focus()
	}
	m.featTranslateIn.Blur()
	return m, nil
}

func (m RecordModel) executeFeatureAction() (tea.Model, tea.Cmd) {
	switch m.featIndex {
	case 0:
		m.featDiarization = !m.featDiarization
		return m, nil
	case 1:
		m.featTimestamps = !m.featTimestamps
		return m, nil
	case 2:
		m.featModeIdx = (m.featModeIdx + 1) % 2
		return m, nil
	case 3:
		m.featIndex = 4
		return m.updateFeatureFocus()
	case 4: // Re-transcribe audio with selected options
		m.featTranslateIn.Blur()
		m.config.SpeakerDiarization = m.featDiarization
		m.config.IncludeTimestamps = m.featTimestamps
		if m.featModeIdx == 1 {
			m.config.TranscriptionMode = "verbatim"
		} else {
			m.config.TranscriptionMode = "smart"
		}
		m.config.TranslateTo = strings.TrimSpace(m.featTranslateIn.Value())
		m.transcribeStatus = ""
		m.transcribeErr = nil
		m.state = StateTranscribing
		return m, m.beginTranscription()
	case 5: // Summarize & Key Points
		m.featTranslateIn.Blur()
		m.transcribeStatus = "Generating summary & key points..."
		m.state = StateTranscribing
		return m, tea.Batch(m.spinner.Tick, m.startPostProcessCmd("summarize"))
	case 6: // Polish / Clean formatting
		m.featTranslateIn.Blur()
		m.transcribeStatus = "Polishing transcript formatting..."
		m.state = StateTranscribing
		return m, tea.Batch(m.spinner.Tick, m.startPostProcessCmd("cleanup"))
	}
	return m, nil
}

func (m RecordModel) executePostRecordChoice() (tea.Model, tea.Cmd) {
	switch m.choiceIndex {
	case 0: // Save Audio
		m.transcribeAfterSave = false
		m.focusIndex = 0
		m.state = StateSaving
		return m.updateFocus()
	case 1: // Transcribe with AI
		m.transcribeAfterSave = false
		m.state = StateTranscribing
		return m, m.beginTranscription()
	case 2: // Save Audio & Transcribe
		m.transcribeAfterSave = true
		m.focusIndex = 0
		m.state = StateSaving
		return m.updateFocus()
	case 3: // Discard
		if m.recorder != nil {
			m.recorder.ClearRecovery()
		}
		m.cleanupRecorder()
		m.discarded = true
		return m, tea.Quit
	}
	return m, nil
}

func (m RecordModel) saveAudioFile() (tea.Model, tea.Cmd) {
	if m.recorder == nil {
		m.err = fmt.Errorf("recorder not initialized")
		return m, nil
	}
	baseName := strings.TrimSpace(m.fileNameInput.Value())
	if baseName == "" {
		baseName = fmt.Sprintf("recording_%s", time.Now().Format("2006-01-02_15-04-05"))
	}
	dir := config.ExpandPath(m.dirInput.Value())
	if dir == "" {
		dir = m.config.DefaultDirectory
	}

	ext := m.formats[m.formatIndex]
	m.fileName = baseName + "." + ext
	m.filePath = filepath.Join(dir, m.fileName)

	if _, err := m.recorder.Save(m.filePath, ext); err != nil {
		m.err = err
		return m, nil
	}
	m.audioSaved = true

	_ = config.AddToHistory(config.HistoryEntry{
		Timestamp: time.Now(),
		FileName:  m.fileName,
		FilePath:  m.filePath,
		Format:    ext,
		Type:      "audio",
	})

	if m.transcribeAfterSave {
		m.transcribeAfterSave = false
		m.state = StateTranscribing
		return m, m.beginTranscription()
	}

	if m.returnToReviewAfterAudioSave {
		m.returnToReviewAfterAudioSave = false
		m.reviewStatusMsg = fmt.Sprintf("✓ Audio saved to %s", m.filePath)
		m.state = StateTranscriptReview
		return m, nil
	}

	m.state = StateFinished
	return m, nil
}

func (m RecordModel) saveTranscriptFile() (tea.Model, tea.Cmd) {
	baseName := strings.TrimSpace(m.transcriptFileNameInput.Value())
	if baseName == "" {
		baseName = fmt.Sprintf("transcript_%s", time.Now().Format("2006-01-02_15-04-05"))
	}

	var dir string
	if m.audioSaved && m.filePath != "" {
		// Keep audio and transcript in the exact same parent folder
		dir = filepath.Dir(m.filePath)
	} else {
		dir = config.ExpandPath(m.dirInput.Value())
		if dir == "" {
			dir = m.config.DefaultDirectory
		}
	}

	if err := os.MkdirAll(dir, 0755); err != nil {
		m.err = err
		return m, nil
	}

	ext := m.transcriptFormats[m.transcriptFormatIndex]
	m.transcriptFileName = baseName + "." + ext
	m.transcriptPath = filepath.Join(dir, m.transcriptFileName)

	var content string
	if ext == "md" {
		providerInfo := m.usedProvider
		if m.usedModel != "" {
			providerInfo = fmt.Sprintf("%s (%s)", m.usedProvider, m.usedModel)
		}
		content = fmt.Sprintf("# Transcript\n\n*Generated: %s | Engine: %s*\n\n%s\n",
			time.Now().Format("2006-01-02 15:04:05"),
			providerInfo,
			m.transcript,
		)
	} else {
		content = m.transcript + "\n"
	}

	if err := os.WriteFile(m.transcriptPath, []byte(content), 0644); err != nil {
		m.err = err
		return m, nil
	}
	m.transcriptSaved = true

	// Optionally save the audio recording into the same parent folder
	if m.saveAudioWithTranscript && m.recorder != nil && !m.audioSaved {
		audioBaseName := strings.TrimSpace(m.fileNameInput.Value())
		if audioBaseName == "" {
			audioBaseName = baseName
		}
		audioExt := m.config.DefaultFormat
		if audioExt == "" {
			audioExt = "wav"
		}
		m.fileName = audioBaseName + "." + audioExt
		m.filePath = filepath.Join(dir, m.fileName)
		if _, err := m.recorder.Save(m.filePath, audioExt); err != nil {
			m.err = err
			return m, nil
		}
		m.audioSaved = true
		_ = config.AddToHistory(config.HistoryEntry{
			Timestamp:      time.Now(),
			FileName:       m.fileName,
			FilePath:       m.filePath,
			Format:         audioExt,
			Type:           "audio",
			TranscriptPath: m.transcriptPath,
		})
	} else if m.recorder != nil && !m.audioSaved {
		m.recorder.ClearRecovery()
	}

	_ = config.AddToHistory(config.HistoryEntry{
		Timestamp: time.Now(),
		FileName:  m.transcriptFileName,
		FilePath:  m.transcriptPath,
		Format:    ext,
		Type:      "transcript",
	})

	m.saveAudioWithTranscript = false
	m.state = StateFinished
	return m, nil
}

func (m RecordModel) openTargetForFinished() string {
	if m.audioSaved && m.transcriptSaved && m.transcriptPath != "" {
		path := strings.TrimRight(m.transcriptPath, `/\`)
		if i := strings.LastIndexAny(path, `/\`); i >= 0 {
			if i == 0 {
				return path[:1]
			}
			return path[:i]
		}
		return "."
	}
	if m.transcriptSaved && m.transcriptPath != "" {
		return m.transcriptPath
	}
	if m.audioSaved && m.filePath != "" {
		return m.filePath
	}
	return ""
}

func (m RecordModel) updateFocus() (tea.Model, tea.Cmd) {
	var cmd tea.Cmd
	if m.state == StateSaving {
		switch m.focusIndex {
		case 0:
			cmd = m.fileNameInput.Focus()
			m.dirInput.Blur()
		case 1:
			m.fileNameInput.Blur()
			m.dirInput.Blur()
		case 2:
			m.fileNameInput.Blur()
			cmd = m.dirInput.Focus()
		}
		return m, cmd
	}

	if m.state == StateSavingTranscript {
		m.fileNameInput.Blur()
		m.transcriptFileNameInput.Blur()
		m.dirInput.Blur()
		if m.saveAudioWithTranscript {
			switch m.focusIndex {
			case 0:
				cmd = m.fileNameInput.Focus()
			case 1:
				cmd = m.transcriptFileNameInput.Focus()
			case 3:
				cmd = m.dirInput.Focus()
			}
			return m, cmd
		}
		switch m.focusIndex {
		case 0:
			cmd = m.transcriptFileNameInput.Focus()
		case 2:
			if !m.audioSaved {
				cmd = m.dirInput.Focus()
			}
		}
		return m, cmd
	}

	return m, nil
}

func (m RecordModel) View() string {
	if m.discarded {
		return lipgloss.NewStyle().Foreground(MutedColor).Padding(1, 2).Render("🗑️  Recording discarded.")
	}

	var s strings.Builder

	if m.err != nil {
		s.WriteString(ErrorStyle.Render(fmt.Sprintf("Error: %v", m.err)))
		s.WriteString("\n\n")
		s.WriteString(StatusStyle.Render("Press 'q' to exit"))
		return lipgloss.NewStyle().Padding(1, 2).Render(s.String())
	}

	switch m.state {
	case StateStarting:
		if m.mode == ModeTranscript {
			s.WriteString(TitleStyle.Render("🤖 Initializing EchoMind Transcript..."))
		} else {
			s.WriteString(TitleStyle.Render("🚀 Initializing EchoMind..."))
		}
		s.WriteString("\n\n")
		s.WriteString(m.progress.View())
		s.WriteString("\n\n")
		s.WriteString(StatusStyle.Render("Preparing your recording session..."))

	case StateRecording:
		if m.mode == ModeTranscript {
			s.WriteString(TitleStyle.Render("🎙️  Voice Transcription"))
		} else {
			s.WriteString(TitleStyle.Render("🎙️  Recording Session"))
		}
		s.WriteString("\n\n")

		indicator := lipgloss.NewStyle().Foreground(ErrorColor).Render("● REC")
		if m.isPaused {
			indicator = lipgloss.NewStyle().Foreground(AccentColor).Render("⏸ PAUSED")
		} else if !m.blink {
			indicator = lipgloss.NewStyle().Foreground(MutedColor).Render("● REC")
		}

		duration := time.Since(m.startTime) - m.pausedTime
		if m.isPaused {
			duration = m.pauseStart.Sub(m.startTime) - m.pausedTime
		}
		timerStr := lipgloss.NewStyle().Foreground(SecondaryColor).Bold(true).Render(duration.Round(time.Second).String())

		s.WriteString(fmt.Sprintf("%s   %s\n\n", indicator, timerStr))

		s.WriteString(PromptStyle.Render("Waveform:"))
		s.WriteString("\n")

		if m.config.WaveformOrientation == "horizontal" {
			s.WriteString(renderHorizontalWave(m.waveform))
		} else {
			startIdx := len(m.waveform) - 25
			if startIdx < 0 {
				startIdx = 0
			}
			for _, v := range m.waveform[startIdx:] {
				barLen := int(math.Round(v * 30))
				if barLen > 30 {
					barLen = 30
				}
				if barLen < 1 && v > 0.05 {
					barLen = 1
				}
				if barLen == 0 {
					s.WriteString(StatusStyle.Render("·") + "\n")
				} else {
					s.WriteString(lipgloss.NewStyle().Foreground(MainColor).Render(strings.Repeat("█", barLen)) + "\n")
				}
			}
		}

		s.WriteString("\n")
		if m.mode == ModeTranscript {
			s.WriteString(StatusStyle.Render("Press ENTER to stop & transcribe, 'c' to cancel"))
		} else {
			s.WriteString(StatusStyle.Render("Press ENTER to stop, 'c' to cancel"))
		}

	case StatePostRecordChoice:
		s.WriteString(TitleStyle.Render("🎯 Recording Captured"))
		s.WriteString("\n\n")
		if m.recordedAt > 0 {
			s.WriteString(InfoStyle.Render(fmt.Sprintf("Duration: %s", m.recordedAt.Round(time.Millisecond*100))))
			s.WriteString("\n\n")
		}
		s.WriteString(PromptStyle.Render("What would you like to do with this recording?"))
		s.WriteString("\n\n")

		options := []string{
			"1. 💾 Save Audio",
			"2. 🤖 Transcribe with AI",
			"3. 📦 Save Audio & Transcribe",
			"4. 🗑️  Discard Recording",
		}
		for i, opt := range options {
			if i == m.choiceIndex {
				s.WriteString(lipgloss.NewStyle().
					Foreground(lipgloss.Color("#FFFFFF")).
					Background(MainColor).
					Bold(true).
					Padding(0, 1).
					Render("> " + opt))
			} else {
				s.WriteString(lipgloss.NewStyle().
					Foreground(lipgloss.Color("#CCCCCC")).
					Padding(0, 1).
					Render("  " + opt))
			}
			s.WriteString("\n")
		}
		s.WriteString("\n")
		s.WriteString(StatusStyle.Render("(up/down or 1-4 to select, enter to confirm, esc to quit)"))

	case StateSaving:
		s.WriteString(TitleStyle.Render("💾 Save Recording"))
		s.WriteString("\n\n")

		s.WriteString(m.renderField("File Name:", m.fileNameInput.View(), m.focusIndex == 0))
		s.WriteString("\n")

		s.WriteString(m.renderField("File Format (Left/Right arrows):", renderOptionChips(m.formats, m.formatIndex, true), m.focusIndex == 1))
		s.WriteString("\n")

		s.WriteString(m.renderField("Save Directory:", m.dirInput.View(), m.focusIndex == 2))
		s.WriteString("\n")

		s.WriteString(StatusStyle.Render("(arrows/tab to navigate, enter to confirm, esc to go back)"))

	case StateTranscribing:
		s.WriteString(TitleStyle.Render("🤖 Transcribing Audio"))
		s.WriteString("\n\n")
		provider := m.config.AIProvider
		if provider == "" {
			provider = "gemini"
		}
		model := m.config.AIModel
		if model == "" {
			model = config.DefaultModelForProvider(provider)
		}
		statusLine := fmt.Sprintf("Sending audio to %s (%s)...",
			lipgloss.NewStyle().Foreground(SecondaryColor).Bold(true).Render(strings.ToUpper(provider)),
			model,
		)
		if m.transcribeStatus != "" {
			statusLine = m.transcribeStatus
		} else if m.batchTotal > 1 {
			statusLine = fmt.Sprintf("Transcribing batch %d/%d with %s (%s)...",
				m.batchCurrent, m.batchTotal,
				lipgloss.NewStyle().Foreground(SecondaryColor).Bold(true).Render(strings.ToUpper(provider)),
				model,
			)
		}
		s.WriteString(fmt.Sprintf("%s %s\n\n", m.spinner.View(), statusLine))
		s.WriteString(StatusStyle.Render("Please wait while AI processes your request... (ctrl+c to cancel)"))

	case StateTranscriptError:
		s.WriteString(TitleStyle.Render("⚠️  Transcription Failed"))
		s.WriteString("\n\n")
		s.WriteString(ErrorStyle.Render(m.transcribeErr.Error()))
		s.WriteString("\n\n")
		if m.recorder != nil && !m.audioSaved {
			s.WriteString(StatusStyle.Render("Press 'r' to retry, 's' to save audio instead, 'q' to exit"))
		} else {
			s.WriteString(StatusStyle.Render("Press 'r' to retry, 'q' to exit"))
		}

	case StateTranscriptReview:
		s.WriteString(TitleStyle.Render("📝 Transcript Review"))
		s.WriteString("\n\n")

		meta := fmt.Sprintf("Provider: %s | Model: %s", strings.ToUpper(m.usedProvider), m.usedModel)
		if m.recordedAt > 0 {
			meta += fmt.Sprintf(" | Duration: %s", m.recordedAt.Round(time.Second))
		}
		if m.batchCount > 1 {
			meta += fmt.Sprintf(" | Batches: %d", m.batchCount)
		}
		if m.languageCode != "" {
			meta += fmt.Sprintf(" | Lang: %s", m.languageCode)
		}
		s.WriteString(StatusStyle.Render(meta))
		s.WriteString("\n\n")

		boxStyle := lipgloss.NewStyle().
			Border(lipgloss.RoundedBorder()).
			BorderForeground(SecondaryColor).
			Padding(0, 1)
		s.WriteString(boxStyle.Render(m.viewport.View()))
		s.WriteString("\n")

		if m.reviewStatusMsg != "" {
			s.WriteString("\n")
			s.WriteString(InfoStyle.Render(m.reviewStatusMsg))
		}
		s.WriteString("\n")

		actions := "'s'/enter: save transcript  •  'f': AI features  •  'c': copy"
		if m.originalTranscript != "" {
			actions += "  •  'z': restore original"
		}
		if m.recorder != nil && !m.audioSaved {
			actions += "  •  'b': save both  •  'a': save audio"
		}
		if m.mode != ModeFileTranscript {
			actions += "  •  'r': record again"
		}
		actions += "  •  'q': exit"
		s.WriteString(StatusStyle.Render(actions))

	case StateTranscriptFeatures:
		s.WriteString(TitleStyle.Render("✨ AI Transcript Features"))
		s.WriteString("\n\n")

		modes := []string{"smart", "verbatim"}
		s.WriteString(StatusStyle.Render("── Re-transcribe Audio With Features ──") + "\n")
		s.WriteString(m.renderInlineOption("Separate Speakers:", renderBoolChips(m.featDiarization), m.featIndex == 0))
		s.WriteString(m.renderInlineOption("Timestamps [MM:SS]:", renderBoolChips(m.featTimestamps), m.featIndex == 1))
		s.WriteString(m.renderInlineOption("Mode:", renderOptionChips(modes, m.featModeIdx, true), m.featIndex == 2))
		s.WriteString(m.renderInlineOption("Translate To:", m.featTranslateIn.View(), m.featIndex == 3))
		s.WriteString(m.renderActionRow("▶ Re-transcribe Audio with Selected Features", m.featIndex == 4))
		s.WriteString("\n")

		s.WriteString(StatusStyle.Render("── Quick AI Actions (On Current Transcript) ──") + "\n")
		s.WriteString(m.renderActionRow("✨ Summarize & Key Points", m.featIndex == 5))
		s.WriteString(m.renderActionRow("🧹 Polish & Clean Formatting", m.featIndex == 6))
		s.WriteString("\n")

		s.WriteString(StatusStyle.Render("(up/down to move, left/right or space to toggle, enter to apply, esc to go back)"))

	case StateSavingTranscript:
		header := "💾 Save Transcript"
		if m.saveAudioWithTranscript {
			header = "📦 Save Audio & Transcript"
		}
		s.WriteString(TitleStyle.Render(header))
		s.WriteString("\n\n")

		if m.saveAudioWithTranscript {
			s.WriteString(m.renderField("Audio File Name:", m.fileNameInput.View(), m.focusIndex == 0))
			s.WriteString("\n")
			s.WriteString(m.renderField("Transcript File Name:", m.transcriptFileNameInput.View(), m.focusIndex == 1))
			s.WriteString("\n")
			s.WriteString(m.renderField("Transcript Format (Left/Right arrows):", renderOptionChips(m.transcriptFormats, m.transcriptFormatIndex, true), m.focusIndex == 2))
			s.WriteString("\n")
			s.WriteString(m.renderField("Save Directory (for both files):", m.dirInput.View(), m.focusIndex == 3))
			s.WriteString("\n")
		} else {
			s.WriteString(m.renderField("File Name:", m.transcriptFileNameInput.View(), m.focusIndex == 0))
			s.WriteString("\n")
			s.WriteString(m.renderField("Transcript Format (Left/Right arrows):", renderOptionChips(m.transcriptFormats, m.transcriptFormatIndex, true), m.focusIndex == 1))
			s.WriteString("\n")
			if m.audioSaved && m.filePath != "" {
				s.WriteString(m.renderField("Save Directory (same folder as audio):", StatusStyle.Render(filepath.Dir(m.filePath)), false))
				s.WriteString("\n")
			} else {
				s.WriteString(m.renderField("Save Directory:", m.dirInput.View(), m.focusIndex == 2))
				s.WriteString("\n")
			}
		}

		s.WriteString(StatusStyle.Render("(arrows/tab to navigate, enter to confirm, esc to return to review)"))

	case StateSavingInProgress:
		s.WriteString(TitleStyle.Render("💾 Saving Recording..."))
		s.WriteString("\n\n")
		s.WriteString(fmt.Sprintf("%s Processing and encoding audio file...", m.spinner.View()))
		s.WriteString("\n\n")
		s.WriteString(StatusStyle.Render("Please wait"))

	case StateFinished:
		if m.transcriptSaved && m.audioSaved {
			s.WriteString(TitleStyle.Render("✅ Audio & Transcript Saved!"))
		} else if m.transcriptSaved {
			s.WriteString(TitleStyle.Render("✅ Transcript Saved!"))
		} else {
			s.WriteString(TitleStyle.Render("✅ Recording Saved!"))
		}
		s.WriteString("\n\n")

		if m.audioSaved && m.transcriptSaved {
			s.WriteString(fmt.Sprintf("%s %s\n", PromptStyle.Render("Audio File:"), m.fileName))
			s.WriteString(fmt.Sprintf("%s %s\n", PromptStyle.Render("Transcript File:"), m.transcriptFileName))
			s.WriteString(fmt.Sprintf("%s %s\n", PromptStyle.Render("Folder:"), filepath.Dir(m.transcriptPath)))
		} else {
			if m.audioSaved {
				s.WriteString(fmt.Sprintf("%s %s\n", PromptStyle.Render("Audio File:"), m.fileName))
				s.WriteString(fmt.Sprintf("%s %s\n", PromptStyle.Render("Location:"), filepath.Dir(m.filePath)))
			}
			if m.transcriptSaved {
				s.WriteString(fmt.Sprintf("%s %s\n", PromptStyle.Render("Transcript File:"), m.transcriptFileName))
				s.WriteString(fmt.Sprintf("%s %s\n", PromptStyle.Render("Location:"), filepath.Dir(m.transcriptPath)))
			}
		}
		if m.reviewStatusMsg != "" {
			s.WriteString("\n")
			s.WriteString(InfoStyle.Render(m.reviewStatusMsg))
		}
		s.WriteString("\n")
		s.WriteString(lipgloss.NewStyle().Foreground(SecondaryColor).Render("Your voice has been captured in the digital void."))
		s.WriteString("\n\n")

		var hints []string
		if m.audioSaved && m.transcriptSaved {
			hints = append(hints, "'o' to open folder")
		} else {
			hints = append(hints, "'o' to open")
		}
		if m.transcript != "" {
			hints = append(hints, "'c' to copy")
		}
		if m.audioSaved && m.transcript == "" && m.recorder != nil {
			hints = append(hints, "'t' to transcribe")
		}
		if m.mode != ModeFileTranscript {
			hints = append(hints, "'r' to start again")
		}
		hints = append(hints, "'q' to exit")
		s.WriteString(StatusStyle.Render("Press " + strings.Join(hints, ", ")))
	}

	return lipgloss.NewStyle().Padding(1, 2).Render(s.String())
}

func wrapText(text string, width int) string {
	if width <= 0 {
		return text
	}
	paragraphs := strings.Split(text, "\n")
	var out []string
	for _, para := range paragraphs {
		para = strings.TrimRight(para, " \t\r")
		if para == "" {
			out = append(out, "")
			continue
		}
		words := strings.Fields(para)
		if len(words) == 0 {
			out = append(out, "")
			continue
		}
		var line strings.Builder
		lineLen := 0
		for _, w := range words {
			wLen := len([]rune(w))
			if lineLen == 0 {
				line.WriteString(w)
				lineLen = wLen
			} else if lineLen+1+wLen <= width {
				line.WriteByte(' ')
				line.WriteString(w)
				lineLen += 1 + wLen
			} else {
				out = append(out, line.String())
				line.Reset()
				line.WriteString(w)
				lineLen = wLen
			}
		}
		if line.Len() > 0 {
			out = append(out, line.String())
		}
	}
	return strings.Join(out, "\n")
}

func normalizeWaveformLevel(amp, noiseFloor, peakLevel float64) (norm, nextNoise, nextPeak float64) {
	if noiseFloor <= 0 {
		noiseFloor = 0.005
	}
	if peakLevel < 0.08 {
		peakLevel = 0.08
	}

	if amp < noiseFloor {
		noiseFloor = noiseFloor*0.7 + amp*0.3
	} else if amp < noiseFloor*2.2 {
		noiseFloor = noiseFloor*0.97 + amp*0.03
	}
	if noiseFloor < 0.0015 {
		noiseFloor = 0.0015
	} else if noiseFloor > 0.08 {
		noiseFloor = 0.08
	}

	gate := noiseFloor*1.35 + 0.002
	signal := amp - gate
	if signal <= 0 {
		peakLevel = peakLevel * 0.985
		if peakLevel < 0.08 {
			peakLevel = 0.08
		}
		return 0, noiseFloor, peakLevel
	}

	if signal > peakLevel {
		peakLevel = peakLevel*0.4 + signal*0.6
	} else {
		peakLevel = peakLevel * 0.985
	}
	if peakLevel < 0.08 {
		peakLevel = 0.08
	}

	ratio := signal / peakLevel
	if ratio > 1.0 {
		ratio = 1.0
	}
	return math.Pow(ratio, 0.65), noiseFloor, peakLevel
}

func renderHorizontalWave(waveform []float64) string {
	maxHalfHeight := 4 // 4 up, 4 down, 1 center = 9 lines total
	var lines []string

	width := len(waveform)
	height := maxHalfHeight*2 + 1
	grid := make([][]rune, height)
	for i := range grid {
		grid[i] = make([]rune, width)
		for j := range grid[i] {
			grid[i][j] = ' '
		}
	}

	center := maxHalfHeight
	for col, v := range waveform {
		if v < 0 {
			v = 0
		} else if v > 1 {
			v = 1
		}
		h := int(math.Round(v * float64(maxHalfHeight)))
		if h == 0 && v > 0.08 {
			h = 1
		}

		grid[center][col] = '━'
		for i := 1; i <= h; i++ {
			if center-i >= 0 {
				grid[center-i][col] = '█'
			}
			if center+i < height {
				grid[center+i][col] = '█'
			}
		}
	}

	for r := 0; r < height; r++ {
		var line strings.Builder
		for c := 0; c < width; c++ {
			char := grid[r][c]
			style := lipgloss.NewStyle().Foreground(MainColor)
			if char == '━' {
				style = style.Foreground(SecondaryColor)
			}
			line.WriteString(style.Render(string(char)))
		}
		lines = append(lines, line.String())
	}

	return strings.Join(lines, "\n")
}

func openFile(path string) error {
	var cmd string
	var args []string

	switch runtime.GOOS {
	case "windows":
		cmd = "cmd"
		args = []string{"/c", "start", "", path}
	case "darwin":
		cmd = "open"
		args = []string{path}
	default:
		cmd = "xdg-open"
		args = []string{path}
	}

	return exec.Command(cmd, args...).Start()
}

func (m RecordModel) renderField(label string, value string, focused bool) string {
	labelStyle := PromptStyle
	if focused {
		labelStyle = labelStyle.Copy().Foreground(lipgloss.Color("#FFF")).Background(MainColor).Padding(0, 1)
	}
	return fmt.Sprintf("%s\n%s\n", labelStyle.Render(label), value)
}

func (m RecordModel) renderInlineOption(label string, value string, focused bool) string {
	labelStyle := PromptStyle.Copy().Width(21)
	if focused {
		labelStyle = labelStyle.Copy().Foreground(lipgloss.Color("#FFF")).Background(MainColor).Padding(0, 1)
	} else {
		labelStyle = labelStyle.Copy().Padding(0, 1)
	}
	return fmt.Sprintf("%s %s\n", labelStyle.Render(label), value)
}

func (m RecordModel) renderActionRow(label string, focused bool) string {
	if focused {
		return lipgloss.NewStyle().
			Foreground(lipgloss.Color("#000")).
			Background(SecondaryColor).
			Bold(true).
			Padding(0, 1).
			Render(label) + "\n"
	}
	return lipgloss.NewStyle().
		Foreground(SecondaryColor).
		Padding(0, 1).
		Render(label) + "\n"
}
