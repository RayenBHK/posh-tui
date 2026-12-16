use crate::app::{App, Mode};
use ratatui::{
    layout::Rect,
    style::{Color, Style},
    widgets::Paragraph,
    Frame,
};

pub(crate) fn draw_statusbar(frame: &mut Frame, app: &App, area: Rect) {
    let keys = match app.mode {
        Mode::Search => " Esc: clear  ↑↓: select  Enter: browse",
        _ => " ?: help  q: quit  /: search  Space: preview  p: immersive  Enter: apply",
    };
    let mut lines = Vec::new();
    if let Some(warning) = &app.config_warning {
        lines.push(warning.lines().next().unwrap_or("Preferences warning"));
    }
    if let Some(notice) = &app.catalogue_notice {
        lines.push(notice.lines().next().unwrap_or("Catalogue warning"));
    }
    lines.push(keys);
    frame.render_widget(
        Paragraph::new(lines.join("\n")).style(Style::default().fg(Color::Gray)),
        area,
    );
}
