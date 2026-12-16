mod immersive;
mod normal;
mod overlay;
mod search;

use crate::app::{App, Mode};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseEvent, MouseEventKind};

pub(super) fn handle_key_event(app: &mut App, key: KeyEvent) {
    if key.kind == KeyEventKind::Release {
        return;
    }
    let movement = matches!(
        key.code,
        KeyCode::Up
            | KeyCode::Down
            | KeyCode::PageUp
            | KeyCode::PageDown
            | KeyCode::Left
            | KeyCode::Right
    ) || (app.mode == Mode::Normal && matches!(key.code, KeyCode::Char('j' | 'k')));
    if key.kind == KeyEventKind::Repeat && !movement {
        return;
    }
    if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
        app.should_quit = true;
        return;
    }
    match app.mode {
        Mode::Normal => normal::handle_normal(app, key.code, key.modifiers),
        Mode::Search => search::handle_search(app, key.code),
        Mode::Immersive => immersive::handle_immersive(app, key.code, key.modifiers),
        Mode::Help | Mode::Review | Mode::Message => overlay::handle_overlay(app, key.code),
    }
}

pub(super) fn handle_mouse(app: &mut App, mouse: MouseEvent) {
    let offset = match mouse.kind {
        MouseEventKind::ScrollUp => -1,
        MouseEventKind::ScrollDown => 1,
        _ => return,
    };
    match app.mode {
        Mode::Normal | Mode::Search => app.move_by(offset),
        Mode::Review | Mode::Help | Mode::Message => {
            app.scroll = app.scroll.saturating_add_signed(offset as i16)
        }
        Mode::Immersive => {}
    }
}
