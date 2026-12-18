//! Terminal rendering prototypes built with Ratatui.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, List, ListItem, ListState, Paragraph};
use std::time::Duration;

const BRAND: Color = Color::Rgb(125, 86, 244);
const MINT: Color = Color::Rgb(4, 181, 117);
const AMBER: Color = Color::Rgb(239, 145, 15);
const CORAL: Color = Color::Rgb(242, 93, 148);
const MUTED: Color = Color::Rgb(139, 139, 156);
const TEXT: Color = Color::Rgb(230, 230, 240);

fn panel(title: &'static str, accent: Color) -> Block<'static> {
    Block::default()
        .title(Span::styled(
            format!("  {title}  "),
            Style::default().fg(accent).add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(accent))
}

fn header(title: &str, subtitle: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(
            " ◉ ",
            Style::default().fg(BRAND).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("ECHOMIND  /  {title}"),
            Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!("     {subtitle}"), Style::default().fg(MUTED)),
    ])
}

/// Draw the live recording screen.
pub fn render_recording_shell(frame: &mut Frame<'_>, status: &str) {
    let areas = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(3),
            Constraint::Length(2),
        ])
        .split(frame.area());

    let title = Paragraph::new(header("VOICE NOTES", "READY")).block(panel("SESSION", BRAND));
    frame.render_widget(title, areas[0]);

    let body = Paragraph::new(status)
        .style(Style::default().fg(TEXT))
        .wrap(ratatui::widgets::Wrap { trim: true })
        .block(panel("STATUS", MINT));
    frame.render_widget(body, areas[1]);

    frame.render_widget(
        Paragraph::new("ENTER  stop     P / SPACE  pause     C / ESC  cancel")
            .style(Style::default().fg(TEXT))
            .alignment(Alignment::Center)
            .block(panel("CONTROLS", MUTED)),
        areas[2],
    );
}

/// Draw recording status plus a compact waveform in the configured orientation.
pub fn render_live_recording(
    frame: &mut Frame<'_>,
    status: &str,
    samples: &[f32],
    orientation: &str,
) {
    let areas = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Length(7),
            Constraint::Length(3),
        ])
        .split(frame.area());
    frame.render_widget(
        Paragraph::new(header("RECORDING", "● LIVE CAPTURE")).block(panel("ECHOMIND", BRAND)),
        areas[0],
    );
    frame.render_widget(
        Paragraph::new(status)
            .style(Style::default().fg(TEXT))
            .wrap(ratatui::widgets::Wrap { trim: true })
            .block(panel("SESSION STATUS", MINT)),
        areas[1],
    );
    let waveform = waveform_view(
        samples,
        areas[2].width.saturating_sub(2) as usize,
        orientation,
    );
    frame.render_widget(
        Paragraph::new(waveform)
            .style(Style::default().fg(BRAND).add_modifier(Modifier::BOLD))
            .alignment(Alignment::Center)
            .block(panel("AUDIO WAVEFORM", BRAND)),
        areas[2],
    );
    frame.render_widget(
        Paragraph::new("ENTER  stop     P / SPACE  pause     C / ESC  cancel")
            .style(Style::default().fg(TEXT))
            .alignment(Alignment::Center)
            .block(panel("SHORTCUTS", MUTED)),
        areas[3],
    );
}

fn waveform_view(samples: &[f32], width: usize, orientation: &str) -> String {
    if samples.is_empty() || width == 0 {
        return "Waiting for audio…".into();
    }
    let count = width.clamp(1, 64);
    let start = samples.len().saturating_sub(count * 256);
    let tail = &samples[start..];
    let bars = (0..count)
        .map(|index| {
            let begin = index * tail.len() / count;
            let end = ((index + 1) * tail.len() / count)
                .max(begin + 1)
                .min(tail.len());
            tail[begin..end]
                .iter()
                .map(|sample| sample.abs())
                .fold(0.0_f32, f32::max)
                .clamp(0.0, 1.0)
        })
        .collect::<Vec<_>>();
    if orientation.eq_ignore_ascii_case("vertical") {
        let mut lines = Vec::new();
        for row in (1..=4).rev() {
            lines.push(
                bars.iter()
                    .map(|value| {
                        if *value >= row as f32 / 4.0 {
                            '█'
                        } else {
                            ' '
                        }
                    })
                    .collect::<String>(),
            );
        }
        lines.join("\n")
    } else {
        const LEVELS: [char; 9] = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
        bars.iter()
            .map(|value| LEVELS[(value * 8.0).round() as usize])
            .collect()
    }
}

/// Draw the post-record choices for saving, transcribing, or discarding a recording.
pub struct RecordingSavePreview<'a> {
    pub file_name: &'a str,
    pub directory: &'a str,
    pub format: &'a str,
    pub quality: &'a str,
}

pub fn render_post_record_menu(
    frame: &mut Frame<'_>,
    elapsed: Duration,
    selected: usize,
    dropped_chunks: u64,
    preview: &RecordingSavePreview<'_>,
) {
    let format = preview.format;
    let format_label = format.to_ascii_uppercase();
    let area = frame.area();
    let content = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(5),
        ])
        .split(area);
    frame.render_widget(
        Paragraph::new(header(
            "RECORDING CAPTURED",
            &format!("{} recorded", format_duration(elapsed)),
        ))
        .block(panel("CHOOSE NEXT STEP", BRAND)),
        content[0],
    );
    let save_label = if dropped_chunks > 0 {
        format!("Save partial {format_label} ({dropped_chunks} audio blocks were dropped)")
    } else {
        format!("Save {format_label}")
    };
    let save_style = if selected == 0 {
        Style::default()
            .fg(Color::Black)
            .bg(MINT)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
    };
    let transcribe_style = if selected == 1 {
        Style::default().fg(AMBER).add_modifier(Modifier::BOLD)
    } else {
        Style::default()
    };
    let save_transcribe_style = if selected == 2 {
        Style::default().fg(BRAND).add_modifier(Modifier::BOLD)
    } else {
        Style::default()
    };
    let discard_style = if selected == 3 {
        Style::default().fg(CORAL).add_modifier(Modifier::BOLD)
    } else {
        Style::default()
    };
    frame.render_widget(
        Paragraph::new(format!("  ◉  {save_label}"))
            .style(save_style)
            .block(panel("VOICE NOTE", MINT)),
        content[1],
    );
    frame.render_widget(
        Paragraph::new("  ◌  Transcribe only")
            .style(transcribe_style)
            .block(panel("TRANSCRIPT", AMBER)),
        content[2],
    );
    frame.render_widget(
        Paragraph::new(format!("  ◉  Save {format_label} & Transcribe"))
            .style(save_transcribe_style)
            .block(panel("BOTH", BRAND)),
        content[3],
    );
    frame.render_widget(
        Paragraph::new("  ×  Discard recording")
            .style(discard_style)
            .block(panel("DISCARD", CORAL)),
        content[4],
    );
    frame.render_widget(
        Paragraph::new(format!("File: {}.{format}  •  Quality: {}  •  {}\nSave keeps audio without a transcript. Live sends audio during capture; turn it off for voice-note-only use.\n↑/↓ choose  Enter confirm  f format  q quality  n name  a folder  s save  t transcribe  b both  d discard", preview.file_name, preview.quality, preview.directory))
            .style(Style::default().fg(TEXT))
            .wrap(ratatui::widgets::Wrap { trim: true })
            .block(panel("SAVE OPTIONS & HELP", MUTED)),
        content[5],
    );
}

/// Render a transcript preview and its save/discard actions.
pub fn render_transcript_review(
    frame: &mut Frame<'_>,
    transcript: &str,
    selected: usize,
    scroll: u16,
    status: &str,
) {
    let areas = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(3),
            Constraint::Length(3),
        ])
        .split(frame.area());
    frame.render_widget(
        Paragraph::new(header("TRANSCRIPT REVIEW", "EDIT  /  EXPORT")).block(panel("DRAFT", BRAND)),
        areas[0],
    );
    frame.render_widget(
        Paragraph::new(transcript)
            .style(Style::default().fg(TEXT))
            .scroll((scroll, 0))
            .wrap(ratatui::widgets::Wrap { trim: true })
            .block(panel("TRANSCRIPT TEXT", MINT)),
        areas[1],
    );
    let choices = match selected {
        0 => "[TXT]  Markdown  Discard",
        1 => "TXT  [Markdown]  Discard",
        _ => "TXT  Markdown  [Discard]",
    };
    frame.render_widget(
        Paragraph::new(format!("{choices}  •  Enter save  c copy  u summarize  p polish  r retry  o restore  d discard\n{status}"))
            .style(Style::default().fg(TEXT))
            .wrap(ratatui::widgets::Wrap { trim: true })
            .block(panel("ACTIONS", MUTED)),
        areas[2],
    );
}

/// Render a selectable history list and metadata for the highlighted entry.
pub fn render_history_browser(
    frame: &mut Frame<'_>,
    entries: &[crate::config::HistoryEntry],
    selected: usize,
    status: &str,
) {
    let areas = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(4),
            Constraint::Length(3),
        ])
        .split(frame.area());
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
        .split(areas[1]);
    frame.render_widget(
        Paragraph::new(header("LIBRARY", "RECORDINGS & TRANSCRIPTS"))
            .block(panel("ECHOMIND HISTORY", BRAND)),
        areas[0],
    );
    let items = if entries.is_empty() {
        vec![ListItem::new("No recordings found in history.").style(Style::default().fg(MUTED))]
    } else {
        entries
            .iter()
            .map(|entry| {
                let kind = entry
                    .r#type
                    .as_deref()
                    .unwrap_or("audio")
                    .to_ascii_uppercase();
                let icon = if kind == "TRANSCRIPT" { "▤" } else { "◉" };
                ListItem::new(Line::from(vec![
                    Span::styled(format!("{icon}  "), Style::default().fg(BRAND)),
                    Span::styled(format!("{kind:<10}"), Style::default().fg(MUTED)),
                    Span::styled(entry.file_name.clone(), Style::default().fg(TEXT)),
                ]))
            })
            .collect::<Vec<_>>()
    };
    let mut list_state = ListState::default();
    if !entries.is_empty() {
        list_state.select(Some(selected.min(entries.len() - 1)));
    }
    let list = List::new(items)
        .block(panel("YOUR FILES", BRAND))
        .highlight_symbol("› ")
        .highlight_style(
            Style::default()
                .fg(Color::White)
                .bg(Color::Rgb(45, 36, 76))
                .add_modifier(Modifier::BOLD),
        );
    frame.render_stateful_widget(list, columns[0], &mut list_state);
    let detail = entries
        .get(selected)
        .map(|entry| {
            format!(
                "{}\n\nTYPE\n{}\n\nFORMAT\n{}\n\nSAVED\n{}\n\nLOCATION\n{}\n\nLINKED TRANSCRIPT\n{}",
                entry.file_name,
                entry.r#type.as_deref().unwrap_or("audio"),
                entry.format,
                entry.timestamp,
                entry.file_path,
                entry.transcript_path.as_deref().unwrap_or("(none)")
            )
        })
        .unwrap_or_else(|| "Select a history entry to inspect its details.".into());
    frame.render_widget(
        Paragraph::new(detail)
            .style(Style::default().fg(TEXT))
            .wrap(ratatui::widgets::Wrap { trim: true })
            .block(panel("SELECTED FILE", MINT)),
        columns[1],
    );
    frame.render_widget(
        Paragraph::new(format!(
            "↑/↓ navigate  Enter open  t transcript  q close   {status}"
        ))
        .style(Style::default().fg(TEXT))
        .block(panel("SHORTCUTS", MUTED)),
        areas[2],
    );
}

/// Render editable preferences; API key content is never included in the frame.
pub fn render_config_editor(
    frame: &mut Frame<'_>,
    config: &crate::config::Config,
    selected: usize,
    status: &str,
) {
    let mode = config.transcription_mode.as_deref().unwrap_or("smart");
    let batch = config.batch_minutes.unwrap_or(10);
    let values = [
        format!("Default directory: {}", config.default_directory),
        format!("Default audio format: {}", config.default_format),
        format!("Audio quality: {}", config.default_quality),
        format!("Waveform orientation: {}", config.waveform_orientation),
        format!("AI provider: {}", config.ai_provider),
        format!("AI model: {}", config.ai_model),
        format!(
            "API key: {} (value hidden)",
            if config.api_key.as_deref().is_some_and(|key| !key.is_empty()) {
                "configured"
            } else {
                "not configured"
            }
        ),
        format!("Gemini Live model: {}", config.live_model),
        format!(
            "Live transcription: {}",
            yes_no(config.live_transcription_enabled)
        ),
        format!("Transcription mode: {mode}"),
        format!(
            "Speaker diarization: {}",
            yes_no(config.speaker_diarization)
        ),
        format!("Include timestamps: {}", yes_no(config.include_timestamps)),
        format!(
            "Translate to: {}",
            config.translate_to.as_deref().unwrap_or("(disabled)")
        ),
        format!(
            "Vocabulary: {}",
            config.custom_vocabulary.as_deref().unwrap_or("(empty)")
        ),
        format!("Batch duration: {batch} minutes"),
    ];
    let areas = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(8),
            Constraint::Length(3),
        ])
        .split(frame.area());
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(58), Constraint::Percentage(42)])
        .split(areas[1]);
    frame.render_widget(
        Paragraph::new(header("SETTINGS", "PERSONALIZE YOUR WORKFLOW"))
            .block(panel("ECHOMIND CONFIGURATION", BRAND)),
        areas[0],
    );
    let items = values
        .iter()
        .map(|value| {
            let (label, current) = value.split_once(": ").unwrap_or((value, ""));
            ListItem::new(vec![
                Line::from(Span::styled(label.to_owned(), Style::default().fg(MUTED))),
                Line::from(Span::styled(
                    current.to_owned(),
                    Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
                )),
            ])
        })
        .collect::<Vec<_>>();
    let mut state = ListState::default();
    state.select(Some(selected.min(values.len() - 1)));
    frame.render_stateful_widget(
        List::new(items)
            .block(panel("PREFERENCES", BRAND))
            .highlight_symbol("› ")
            .highlight_style(
                Style::default()
                    .bg(Color::Rgb(45, 36, 76))
                    .add_modifier(Modifier::BOLD),
            ),
        columns[0],
        &mut state,
    );
    let selected_value = values
        .get(selected)
        .map(String::as_str)
        .unwrap_or("Choose a preference from the list.");
    let detail = format!(
        "{}\n\nUse the arrow keys to move through settings. Edit text values directly, cycle choices with Left/Right, and press Enter to toggle switches.\n\nGemini Live is optional. Turn it off to record voice notes without streaming audio to an API.\n\n{status}",
        selected_value
    );
    frame.render_widget(
        Paragraph::new(detail)
            .style(Style::default().fg(TEXT))
            .wrap(ratatui::widgets::Wrap { trim: true })
            .block(panel("SELECTED SETTING", MINT)),
        columns[1],
    );
    frame.render_widget(
        Paragraph::new("↑/↓ move   ←/→ change   type edit   Backspace/Delete clear   Enter toggle   S save   Q exit")
            .style(Style::default().fg(TEXT))
            .alignment(Alignment::Center)
            .block(panel("KEYBOARD", MUTED)),
        areas[2],
    );
}

fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

fn format_duration(duration: Duration) -> String {
    let seconds = duration.as_secs();
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::{
        render_config_editor, render_history_browser, render_post_record_menu,
        render_recording_shell, render_transcript_review,
    };
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use std::time::Duration;

    #[test]
    fn recording_shell_renders_status_and_shortcuts() {
        let backend = TestBackend::new(60, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| render_recording_shell(frame, "Microphone ready"))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let rendered = buffer
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        assert!(rendered.contains("Microphone ready"));
        assert!(rendered.contains("Enter: stop"));
    }

    #[test]
    fn post_record_menu_offers_only_supported_actions() {
        let backend = TestBackend::new(60, 20);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                render_post_record_menu(
                    frame,
                    Duration::from_secs(65),
                    0,
                    0,
                    &super::RecordingSavePreview {
                        file_name: "recording",
                        directory: "~/Recordings",
                        format: "wav",
                        quality: "medium",
                    },
                )
            })
            .unwrap();
        let rendered = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        assert!(rendered.contains("Save WAV"));
        assert!(rendered.contains("Transcribe only"));
        assert!(rendered.contains("Save WAV & Transcribe"));
        assert!(rendered.contains("Discard recording"));
    }

    #[test]
    fn post_record_menu_warns_when_audio_blocks_were_dropped() {
        let backend = TestBackend::new(70, 20);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                render_post_record_menu(
                    frame,
                    Duration::from_secs(10),
                    0,
                    3,
                    &super::RecordingSavePreview {
                        file_name: "recording",
                        directory: "~/Recordings",
                        format: "wav",
                        quality: "medium",
                    },
                )
            })
            .unwrap();
        let rendered = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        assert!(rendered.contains("3 audio blocks were dropped"));
    }

    #[test]
    fn transcript_review_displays_text_and_export_choices() {
        let backend = TestBackend::new(70, 14);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| render_transcript_review(frame, "hello transcript", 0, 0, ""))
            .unwrap();
        let rendered = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        assert!(rendered.contains("Transcript review"));
        assert!(rendered.contains("hello transcript"));
        assert!(rendered.contains("Markdown"));
        assert!(rendered.contains("Discard"));
    }

    #[test]
    fn history_browser_shows_selection_and_linked_transcript() {
        let backend = TestBackend::new(80, 14);
        let mut terminal = Terminal::new(backend).unwrap();
        let entries = vec![crate::config::HistoryEntry {
            timestamp: "2026-12-19T10:00:00Z".into(),
            file_name: "meeting.wav".into(),
            file_path: "C:/recordings/meeting.wav".into(),
            format: "wav".into(),
            r#type: Some("audio".into()),
            transcript_path: Some("C:/recordings/meeting_transcript.md".into()),
        }];
        terminal
            .draw(|frame| render_history_browser(frame, &entries, 0, ""))
            .unwrap();
        let rendered = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        assert!(rendered.contains("meeting.wav"));
        assert!(rendered.contains("meeting_transcript.md"));
    }

    #[test]
    fn config_editor_hides_key_value_and_shows_common_preferences() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        let config = crate::config::Config {
            api_key: Some("do-not-render-this".into()),
            ..crate::config::Config::default()
        };
        terminal
            .draw(|frame| render_config_editor(frame, &config, 0, "Unsaved changes"))
            .unwrap();
        let rendered = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        assert!(rendered.contains("AI provider"));
        assert!(rendered.contains("API key: configured"));
        assert!(!rendered.contains("do-not-render-this"));
    }
}
