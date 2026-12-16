use crate::app::{App, Mode};
use ratatui::{
    layout::{Constraint, Direction, Layout},
    Frame,
};

pub mod components;
pub mod overlays;
pub mod screens;
pub mod utilities;

pub use utilities::ansi::ansi_to_text;

pub fn draw(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    let outer = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(0),
            Constraint::Length(
                1 + u16::from(app.config_warning.is_some())
                    + u16::from(app.catalogue_notice.is_some()),
            ),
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
        Mode::Help => overlays::help::draw_help(frame, &mut app.scroll),
        Mode::Review => overlays::review(frame, app),
        Mode::Message => overlays::message(frame, app),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::themes::Theme;
    use ratatui::{backend::TestBackend, Terminal};

    #[tokio::test]
    async fn test_ui_snapshot() {
        let themes = ["theme1.omp.json", "theme2.omp.json"]
            .iter()
            .map(|name| Theme::from_filename(name).unwrap())
            .collect();
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::app::fixture_app(&root, themes, Default::default());
        app.config.hide_font_warning = true;

        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();

        terminal
            .draw(|f| {
                draw(f, &mut app);
            })
            .unwrap();

        let buffer = terminal.backend().buffer();

        let mut content = String::new();
        for y in 0..buffer.area.height {
            for x in 0..buffer.area.width {
                content.push_str(buffer.cell((x, y)).unwrap().symbol());
            }
            content.push('\n');
        }

        insta::assert_snapshot!(content);
    }
}
