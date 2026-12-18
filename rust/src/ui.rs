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
    let discard_style = if selected == 2 {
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
        Paragraph::new("Save WAV & Transcribe")
            .style(transcribe_style)
            .block(Block::default().borders(Borders::ALL)),
        content[2],
    );
    frame.render_widget(
        Paragraph::new("Discard recording")
            .style(discard_style)
            .block(Block::default().borders(Borders::ALL)),
        content[3],
    );
    frame.render_widget(
        Paragraph::new(
            "Up/Down: select | Enter: confirm | s: save | t: save & transcribe | d: discard",
        ),
        content[4],
    );
}

fn format_duration(duration: Duration) -> String {
    let seconds = duration.as_secs();
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::{render_post_record_menu, render_recording_shell};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use std::time::Duration;

    #[test]
    fn recording_shell_renders_status_and_shortcuts() {
        let backend = TestBackend::new(60, 16);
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
        let backend = TestBackend::new(60, 16);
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
        assert!(rendered.contains("Save WAV & Transcribe"));
        assert!(rendered.contains("Discard recording"));
    }

    #[test]
    fn post_record_menu_warns_when_audio_blocks_were_dropped() {
        let backend = TestBackend::new(70, 16);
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
}
