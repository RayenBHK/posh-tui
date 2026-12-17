use crate::app::{App, Mode};
use ratatui::{
    layout::{Constraint, Direction, Layout},
    widgets::Paragraph,
    Frame,
};

pub mod components;
pub mod overlays;
pub mod screens;
pub mod utilities;

pub use utilities::ansi::ansi_to_text;

pub fn draw(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    app.review_can_confirm = false;
    if !overlays::has_room(area.width, area.height) {
        let message = match (&app.review, app.mode) {
            (crate::app::Review::Committing { .. }, Mode::Review) => "Saving...",
            (_, Mode::Normal) => "Resize or q",
            _ => "Resize or Esc",
        };
        frame.render_widget(Paragraph::new(message), area);
        return;
    }

    let outer = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(0),
            Constraint::Length(components::status_bar::rows(app, area.height)),
        ])
        .split(area);

    if app.is_immersive() {
        screens::immersive_screen::draw_immersive(frame, app);
    } else {
        components::search_bar::draw_search(frame, app, outer[0]);
        screens::main_screen::draw_main(frame, app, outer[1]);
        components::status_bar::draw_statusbar(frame, app, outer[2]);
    }
    match app.mode {
        Mode::Help => app.dialog_rows = overlays::help::draw_help(frame, &mut app.scroll),
        Mode::Review => overlays::review(frame, app),
        Mode::Message => overlays::message(frame, app),
        _ => {}
    }
}

#[cfg(test)]
mod tests;
