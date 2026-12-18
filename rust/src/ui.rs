//! Terminal rendering prototypes built with Ratatui.

use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Borders, Paragraph};
use std::time::Duration;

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

    let title = Paragraph::new("EchoMind • Recording")
        .style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
        .block(Block::default().borders(Borders::ALL));
    frame.render_widget(title, areas[0]);

    let body = Paragraph::new(status).block(Block::default().title("Status").borders(Borders::ALL));
    frame.render_widget(body, areas[1]);

    frame.render_widget(
        Paragraph::new("Enter: stop  •  p/Space: pause  •  c: cancel"),
        areas[2],
    );
}

/// Draw the post-record choices for saving, transcribing, or discarding a recording.
pub fn render_post_record_menu(
    frame: &mut Frame<'_>,
    elapsed: Duration,
    selected: usize,
    dropped_chunks: u64,
) {
    let area = frame.area();
    let content = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(2),
        ])
        .split(area);
    frame.render_widget(
        Paragraph::new(format!("Recording captured — {}", format_duration(elapsed)))
            .style(
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )
            .block(Block::default().borders(Borders::ALL)),
        content[0],
    );
    let save_label = if dropped_chunks > 0 {
        format!("Save partial WAV ({dropped_chunks} audio blocks were dropped)")
    } else {
        "Save WAV".to_owned()
    };
    let save_style = if selected == 0 {
        Style::default()
            .fg(Color::Green)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
    };
    let transcribe_style = if selected == 1 {
        Style::default()
            .fg(Color::Yellow)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
    };
    let save_transcribe_style = if selected == 2 {
        Style::default()
            .fg(Color::Yellow)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
    };
    let discard_style = if selected == 3 {
        Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)
    } else {
        Style::default()
    };
    frame.render_widget(
        Paragraph::new(save_label)
            .style(save_style)
            .block(Block::default().borders(Borders::ALL)),
        content[1],
    );
    frame.render_widget(
        Paragraph::new("Transcribe only")
            .style(transcribe_style)
            .block(Block::default().borders(Borders::ALL)),
        content[2],
    );
    frame.render_widget(
        Paragraph::new("Save WAV & Transcribe")
            .style(save_transcribe_style)
            .block(Block::default().borders(Borders::ALL)),
        content[3],
    );
    frame.render_widget(
        Paragraph::new("Discard recording")
            .style(discard_style)
            .block(Block::default().borders(Borders::ALL)),
        content[4],
    );
    frame.render_widget(
        Paragraph::new(
            "Up/Down: select | Enter: confirm | s: save | t: transcribe | b: both | d: discard",
        ),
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
        Paragraph::new("Transcript review")
            .style(
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )
            .block(Block::default().borders(Borders::ALL)),
        areas[0],
    );
    frame.render_widget(
        Paragraph::new(transcript)
            .scroll((scroll, 0))
            .wrap(ratatui::widgets::Wrap { trim: true })
            .block(
                Block::default()
                    .title("Generated transcript")
                    .borders(Borders::ALL),
            ),
        areas[1],
    );
    let choices = match selected {
        0 => "[TXT]  Markdown  Discard",
        1 => "TXT  [Markdown]  Discard",
        _ => "TXT  Markdown  [Discard]",
    };
    frame.render_widget(
        Paragraph::new(format!("{choices} | Enter: save | c: copy | u: summarize | p: polish | r: retry | o: restore | d: discard\n{}", status)),
        areas[2],
    );
}

/// Render a selectable history list and metadata for the highlighted entry.
pub fn render_history_browser(
    frame: &mut Frame<'_>,
    entries: &[crate::config::HistoryEntry],
    selected: usize,
) {
    let areas = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(4),
            Constraint::Length(2),
        ])
        .split(frame.area());
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
        .split(areas[1]);
    frame.render_widget(
        Paragraph::new("EchoMind history")
            .style(
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )
            .block(Block::default().borders(Borders::ALL)),
        areas[0],
    );
    let list = if entries.is_empty() {
        "No recordings found in history.".to_owned()
    } else {
        entries
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let marker = if index == selected { ">" } else { " " };
                format!(
                    "{marker} [{}] {}",
                    entry.r#type.as_deref().unwrap_or("audio"),
                    entry.file_name
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    frame.render_widget(
        Paragraph::new(list)
            .scroll((selected.saturating_sub(5) as u16, 0))
            .block(Block::default().title("Files").borders(Borders::ALL)),
        columns[0],
    );
    let detail = entries
        .get(selected)
        .map(|entry| {
            format!(
                "Name: {}\nType: {}\nFormat: {}\nSaved: {}\nPath: {}\nTranscript: {}",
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
            .wrap(ratatui::widgets::Wrap { trim: true })
            .block(Block::default().title("Details").borders(Borders::ALL)),
        columns[1],
    );
    frame.render_widget(Paragraph::new("Up/Down: select | q/Esc: close"), areas[2]);
}

/// Render a small keyboard editor for common transcription preferences.
pub fn render_config_editor(
    frame: &mut Frame<'_>,
    config: &crate::config::Config,
    selected: usize,
    status: &str,
) {
    let mode = config.transcription_mode.as_deref().unwrap_or("smart");
    let batch = config.batch_minutes.unwrap_or(10);
    let values = [
        format!("AI provider: {}", config.ai_provider),
        format!("AI model: {}", config.ai_model),
        format!("Transcription mode: {mode}"),
        format!(
            "Speaker diarization: {}",
            yes_no(config.speaker_diarization)
        ),
        format!("Include timestamps: {}", yes_no(config.include_timestamps)),
        format!("Batch duration: {batch} minutes"),
    ];
    let mut lines = vec!["EchoMind configuration".to_owned(), String::new()];
    lines.extend(
        values
            .iter()
            .enumerate()
            .map(|(index, value)| format!("{} {value}", if index == selected { ">" } else { " " })),
    );
    lines.extend([
        String::new(),
        format!(
            "API key configured: {} (value hidden)",
            yes_no(
                config
                    .api_key
                    .as_deref()
                    .is_some_and(|key| !key.trim().is_empty())
            )
        ),
        format!("Directory: {}", config.default_directory),
        format!(
            "Translate to: {}",
            config.translate_to.as_deref().unwrap_or("(disabled)")
        ),
        format!(
            "Vocabulary: {}",
            config.custom_vocabulary.as_deref().unwrap_or("(empty)")
        ),
        String::new(),
        status.to_owned(),
        "Up/Down: field | Left/Right/Enter: change | s: save | q: exit".into(),
    ]);
    let area = frame.area();
    frame.render_widget(
        Paragraph::new(lines.join("\n"))
            .wrap(ratatui::widgets::Wrap { trim: true })
            .block(Block::default().title("Settings").borders(Borders::ALL)),
        area,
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
            .draw(|frame| render_post_record_menu(frame, Duration::from_secs(65), 0, 0))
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
            .draw(|frame| render_post_record_menu(frame, Duration::from_secs(10), 0, 3))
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
            .draw(|frame| render_history_browser(frame, &entries, 0))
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
        assert!(rendered.contains("API key configured: yes"));
        assert!(!rendered.contains("do-not-render-this"));
    }
}
