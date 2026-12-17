use crate::app::{App, Mode};
use crossterm::event::KeyCode;

pub(super) fn handle_overlay(app: &mut App, key: KeyCode) {
    match key {
        KeyCode::Up | KeyCode::Char('k') if app.mode != Mode::Message => {
            app.scroll = app.scroll.saturating_sub(1);
        }
        KeyCode::Down | KeyCode::Char('j') if app.mode != Mode::Message => {
            app.scroll = app.scroll.saturating_add(1);
        }
        KeyCode::Up => app.scroll = app.scroll.saturating_sub(1),
        KeyCode::Down => app.scroll = app.scroll.saturating_add(1),
        KeyCode::PageUp => app.scroll = app.scroll.saturating_sub(app.dialog_rows.max(1)),
        KeyCode::PageDown => app.scroll = app.scroll.saturating_add(app.dialog_rows.max(1)),
        KeyCode::Home => app.scroll = 0,
        KeyCode::End => app.scroll = usize::MAX,
        _ => match app.mode {
            Mode::Help if matches!(key, KeyCode::Char('?') | KeyCode::Esc) => {
                app.mode = Mode::Normal
            }
            Mode::Review if key == KeyCode::Enter => app.confirm_review(),
            Mode::Review if key == KeyCode::Esc => app.cancel_review(),
            Mode::Message => app.mode = app.message_return,
            _ => {}
        },
    }
}
