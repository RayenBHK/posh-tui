use ratatui::{
    layout::{Constraint, Direction, Layout},
    style::{Color, Style},
    widgets::Paragraph,
    Frame,
};

use super::super::components::{preview_pane, theme_list};

pub(crate) fn draw_main(frame: &mut Frame, app: &mut crate::app::App, area: ratatui::layout::Rect) {
    let mut main_area = area;
    if !app.config.hide_font_warning {
        let v_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(0), Constraint::Length(1)])
            .split(area);
        main_area = v_chunks[0];

        let banner = Paragraph::new(
            " ℹ️  Ensure a Nerd Font is installed in your terminal. Press 'N' to dismiss. ",
        )
        .style(Style::default().fg(Color::Black).bg(Color::Yellow));
        frame.render_widget(banner, v_chunks[1]);
    }

    let chunks = panes(main_area);
    theme_list::draw_list(frame, app, chunks[0]);
    preview_pane::draw_preview(frame, app, chunks[1]);
}

pub fn panes(area: ratatui::layout::Rect) -> std::rc::Rc<[ratatui::layout::Rect]> {
    let list_pct = if area.width < 100 { 28 } else { 22 };
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(list_pct),
            Constraint::Percentage(100 - list_pct),
        ])
        .split(area)
}
