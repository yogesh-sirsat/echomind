//! Terminal rendering prototypes built with Ratatui.

use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Borders, Paragraph};

/// Draw the recording screen shell. Audio capture and keyboard actions are wired in a later checkpoint.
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

#[cfg(test)]
mod tests {
    use super::render_recording_shell;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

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
}
