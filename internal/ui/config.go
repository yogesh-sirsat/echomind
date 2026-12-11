package ui

import (
	"fmt"
	"strings"

	"echomind/internal/config"

	"github.com/charmbracelet/bubbles/textinput"
	tea "github.com/charmbracelet/bubbletea"
	"github.com/charmbracelet/lipgloss"
)

const configFieldCount = 13

type ConfigModel struct {
	config       config.Config
	formats      []string
	formatIdx    int
	qualities    []string
	qualityIdx   int
	orientations []string
	orientIdx    int
	dirInput     textinput.Model
	providers    []string
	providerIdx  int
	modelInput   textinput.Model
	apiKeyInput  textinput.Model
	modes        []string
	modeIdx      int
	diarization  bool
	timestamps   bool
	translateIn  textinput.Model
	vocabIn      textinput.Model
	batchOptions []int
	batchIdx     int
	focusIndex   int
	submitted    bool
	err          error
}

func InitialConfigModel(cfg config.Config) ConfigModel {
	di := textinput.New()
	di.Placeholder = defaultDirectoryPlaceholder()
	di.SetValue(cfg.DefaultDirectory)

	formats := []string{"wav", "mp3", "flac"}
	formatIdx := indexOfFold(formats, cfg.DefaultFormat, 0)

	qualities := []string{"low", "medium", "high"}
	qualityIdx := indexOfFold(qualities, cfg.DefaultQuality, 1)

	orientations := []string{"horizontal", "vertical"}
	orientIdx := indexOfFold(orientations, cfg.WaveformOrientation, 0)

	providers := []string{"gemini", "openai", "groq"}
	providerIdx := indexOfFold(providers, cfg.AIProvider, 0)

	mi := textinput.New()
	mi.Placeholder = config.DefaultModelForProvider(providers[providerIdx])
	if cfg.AIModel != "" {
		mi.SetValue(cfg.AIModel)
	} else {
		mi.SetValue(config.DefaultModelForProvider(providers[providerIdx]))
	}

	aki := textinput.New()
	aki.Placeholder = "Optional (uses GEMINI_API_KEY / provider env var)"
	aki.EchoMode = textinput.EchoPassword
	aki.EchoCharacter = '•'
	if cfg.APIKey != "" {
		aki.SetValue(cfg.APIKey)
	}

	modes := []string{"smart", "verbatim"}
	modeIdx := indexOfFold(modes, cfg.TranscriptionMode, 0)

	ti := textinput.New()
	ti.Placeholder = "Optional (e.g. English, Hindi, Spanish)"
	ti.SetValue(cfg.TranslateTo)

	vi := textinput.New()
	vi.Placeholder = "Optional comma-separated terms (e.g. EchoMind, API)"
	vi.SetValue(cfg.CustomVocabulary)

	batchOptions := []int{5, 10, 15}
	batchIdx := 1 // 10 min default
	for i, b := range batchOptions {
		if b == cfg.BatchMinutes {
			batchIdx = i
			break
		}
	}

	return ConfigModel{
		config:       cfg,
		formats:      formats,
		formatIdx:    formatIdx,
		dirInput:     di,
		qualities:    qualities,
		qualityIdx:   qualityIdx,
		orientations: orientations,
		orientIdx:    orientIdx,
		providers:    providers,
		providerIdx:  providerIdx,
		modelInput:   mi,
		apiKeyInput:  aki,
		modes:        modes,
		modeIdx:      modeIdx,
		diarization:  cfg.SpeakerDiarization,
		timestamps:   cfg.IncludeTimestamps,
		translateIn:  ti,
		vocabIn:      vi,
		batchOptions: batchOptions,
		batchIdx:     batchIdx,
		focusIndex:   0,
	}
}

func indexOfFold(list []string, target string, fallback int) int {
	for i, item := range list {
		if strings.EqualFold(item, target) {
			return i
		}
	}
	return fallback
}

func (m ConfigModel) Init() tea.Cmd {
	return textinput.Blink
}

func (m ConfigModel) isTextInputFocus() bool {
	switch m.focusIndex {
	case 3, 5, 6, 10, 11:
		return true
	default:
		return false
	}
}

func (m ConfigModel) saveAndQuit() (tea.Model, tea.Cmd) {
	m.config.DefaultFormat = m.formats[m.formatIdx]
	m.config.DefaultQuality = m.qualities[m.qualityIdx]
	m.config.WaveformOrientation = m.orientations[m.orientIdx]
	m.config.DefaultDirectory = config.ExpandPath(m.dirInput.Value())
	m.config.AIProvider = m.providers[m.providerIdx]
	m.config.AIModel = strings.TrimSpace(m.modelInput.Value())
	m.config.APIKey = strings.TrimSpace(m.apiKeyInput.Value())
	m.config.TranscriptionMode = m.modes[m.modeIdx]
	m.config.SpeakerDiarization = m.diarization
	m.config.IncludeTimestamps = m.timestamps
	m.config.TranslateTo = strings.TrimSpace(m.translateIn.Value())
	m.config.CustomVocabulary = strings.TrimSpace(m.vocabIn.Value())
	m.config.BatchMinutes = m.batchOptions[m.batchIdx]

	err := config.Save(m.config)
	if err != nil {
		m.err = err
		return m, nil
	}
	m.submitted = true
	return m, tea.Quit
}

func (m ConfigModel) Update(msg tea.Msg) (tea.Model, tea.Cmd) {
	switch msg := msg.(type) {
	case tea.KeyMsg:
		key := msg.String()
		switch key {
		case "ctrl+c", "esc":
			return m, tea.Quit
		case "q":
			if !m.isTextInputFocus() {
				return m, tea.Quit
			}
		case "ctrl+s":
			return m.saveAndQuit()

		case "tab", "shift+tab", "up", "down":
			if key == "up" || key == "shift+tab" {
				m.focusIndex = (m.focusIndex - 1 + configFieldCount) % configFieldCount
			} else {
				m.focusIndex = (m.focusIndex + 1) % configFieldCount
			}
			return m.updateFocus()

		case " ":
			switch m.focusIndex {
			case 8:
				m.diarization = !m.diarization
				return m, nil
			case 9:
				m.timestamps = !m.timestamps
				return m, nil
			}

		case "left", "right":
			delta := 1
			if key == "left" {
				delta = -1
			}
			switch m.focusIndex {
			case 0:
				m.formatIdx = (m.formatIdx + delta + len(m.formats)) % len(m.formats)
				return m, nil
			case 1:
				m.qualityIdx = (m.qualityIdx + delta + len(m.qualities)) % len(m.qualities)
				return m, nil
			case 2:
				m.orientIdx = (m.orientIdx + delta + len(m.orientations)) % len(m.orientations)
				return m, nil
			case 4:
				prevDefault := config.DefaultModelForProvider(m.providers[m.providerIdx])
				m.providerIdx = (m.providerIdx + delta + len(m.providers)) % len(m.providers)
				newDefault := config.DefaultModelForProvider(m.providers[m.providerIdx])
				m.modelInput.Placeholder = newDefault
				curModel := strings.TrimSpace(m.modelInput.Value())
				if curModel == "" || curModel == prevDefault {
					m.modelInput.SetValue(newDefault)
				}
				return m, nil
			case 7:
				m.modeIdx = (m.modeIdx + delta + len(m.modes)) % len(m.modes)
				return m, nil
			case 8:
				m.diarization = !m.diarization
				return m, nil
			case 9:
				m.timestamps = !m.timestamps
				return m, nil
			case 12:
				m.batchIdx = (m.batchIdx + delta + len(m.batchOptions)) % len(m.batchOptions)
				return m, nil
			}

		case "enter":
			if m.focusIndex == configFieldCount-1 {
				return m.saveAndQuit()
			}
			m.focusIndex++
			return m.updateFocus()
		}
	}

	var cmd tea.Cmd
	switch m.focusIndex {
	case 3:
		m.dirInput, cmd = m.dirInput.Update(msg)
	case 5:
		m.modelInput, cmd = m.modelInput.Update(msg)
	case 6:
		m.apiKeyInput, cmd = m.apiKeyInput.Update(msg)
	case 10:
		m.translateIn, cmd = m.translateIn.Update(msg)
	case 11:
		m.vocabIn, cmd = m.vocabIn.Update(msg)
	}
	return m, cmd
}

func (m ConfigModel) updateFocus() (tea.Model, tea.Cmd) {
	m.dirInput.Blur()
	m.modelInput.Blur()
	m.apiKeyInput.Blur()
	m.translateIn.Blur()
	m.vocabIn.Blur()

	var cmd tea.Cmd
	switch m.focusIndex {
	case 3:
		cmd = m.dirInput.Focus()
	case 5:
		cmd = m.modelInput.Focus()
	case 6:
		cmd = m.apiKeyInput.Focus()
	case 10:
		cmd = m.translateIn.Focus()
	case 11:
		cmd = m.vocabIn.Focus()
	}
	return m, cmd
}

func (m ConfigModel) View() string {
	if m.submitted {
		return lipgloss.NewStyle().
			Foreground(SecondaryColor).
			Padding(1).
			Render("✨ Configuration saved successfully!")
	}

	if m.err != nil {
		return ErrorStyle.Render(fmt.Sprintf("Error: %v", m.err))
	}

	var s strings.Builder
	s.WriteString(TitleStyle.Render("⚙️  EchoMind Settings"))
	s.WriteString("\n\n")

	s.WriteString(StatusStyle.Render("── Audio & Storage ──") + "\n")
	s.WriteString(m.renderInlineField("Default Format:", renderOptionChips(m.formats, m.formatIdx, true), m.focusIndex == 0))
	s.WriteString(m.renderInlineField("Audio Quality:", renderOptionChips(m.qualities, m.qualityIdx, true), m.focusIndex == 1))
	s.WriteString(m.renderInlineField("Waveform:", renderOptionChips(m.orientations, m.orientIdx, true), m.focusIndex == 2))
	s.WriteString(m.renderInlineField("Save Directory:", m.dirInput.View(), m.focusIndex == 3))
	s.WriteString("\n")

	s.WriteString(StatusStyle.Render("── AI Provider ──") + "\n")
	s.WriteString(m.renderInlineField("Provider:", renderOptionChips(m.providers, m.providerIdx, true), m.focusIndex == 4))
	s.WriteString(m.renderInlineField("Model:", m.modelInput.View(), m.focusIndex == 5))
	s.WriteString(m.renderInlineField("API Key:", m.apiKeyInput.View(), m.focusIndex == 6))
	s.WriteString("\n")

	s.WriteString(StatusStyle.Render("── AI Transcript Features ──") + "\n")
	s.WriteString(m.renderInlineField("Mode:", renderOptionChips(m.modes, m.modeIdx, true), m.focusIndex == 7))
	s.WriteString(m.renderInlineField("Separate Speakers:", renderBoolChips(m.diarization), m.focusIndex == 8))
	s.WriteString(m.renderInlineField("Timestamps:", renderBoolChips(m.timestamps), m.focusIndex == 9))
	s.WriteString(m.renderInlineField("Translate To:", m.translateIn.View(), m.focusIndex == 10))
	s.WriteString(m.renderInlineField("Vocabulary:", m.vocabIn.View(), m.focusIndex == 11))

	batchLabels := []string{"5 MIN", "10 MIN", "15 MIN"}
	s.WriteString(m.renderInlineField("Batch Split:", renderOptionChips(batchLabels, m.batchIdx, false), m.focusIndex == 12))
	s.WriteString("\n")

	s.WriteString(StatusStyle.Render("(up/down/tab to navigate, left/right or space to toggle, ctrl+s or enter on last field to save, esc to quit)"))

	return lipgloss.NewStyle().Padding(1, 2).Render(s.String())
}

func renderBoolChips(enabled bool) string {
	idx := 0
	if enabled {
		idx = 1
	}
	return renderOptionChips([]string{"OFF", "ON"}, idx, false)
}

func renderOptionChips(options []string, activeIdx int, upper bool) string {
	var b strings.Builder
	for i, opt := range options {
		label := opt
		if upper {
			label = strings.ToUpper(label)
		}
		style := lipgloss.NewStyle().Padding(0, 1)
		if i == activeIdx {
			style = style.Foreground(lipgloss.Color("#000000")).Background(MainColor).Bold(true)
		} else {
			style = style.Foreground(MutedColor)
		}
		b.WriteString(style.Render(label) + " ")
	}
	return b.String()
}

func (m ConfigModel) renderInlineField(label string, value string, focused bool) string {
	labelStyle := PromptStyle.Copy().Width(20)
	if focused {
		labelStyle = labelStyle.Copy().Foreground(lipgloss.Color("#FFF")).Background(MainColor).Padding(0, 1)
	} else {
		labelStyle = labelStyle.Copy().Padding(0, 1)
	}
	return fmt.Sprintf("%s %s\n", labelStyle.Render(label), value)
}

func (m ConfigModel) renderField(label string, value string, focused bool) string {
	labelStyle := PromptStyle
	if focused {
		labelStyle = labelStyle.Copy().Foreground(lipgloss.Color("#FFF")).Background(MainColor).Padding(0, 1)
	}
	return fmt.Sprintf("%s\n%s\n", labelStyle.Render(label), value)
}
