use crate::app::{App, Mode, View};
use crate::core::shell_plan::Operation;
use crate::ui::screens::main_screen::is_single_pane;
use crossterm::event::{KeyCode, KeyModifiers};

pub(super) fn handle_normal(app: &mut App, key: KeyCode, mods: KeyModifiers) {
    match key {
        KeyCode::Char('q') => app.should_quit = true,
        KeyCode::Up | KeyCode::Char('k') => app.move_by(-1),
        KeyCode::Down | KeyCode::Char('j') => app.move_by(1),
        KeyCode::Char('g') => app.move_top(),
        KeyCode::Char('G') => app.move_bottom(),
        KeyCode::PageUp => app.move_by(-10),
        KeyCode::PageDown => app.move_by(10),
        KeyCode::Char('<') => {
            app.preview_state.scroll_offset = app.preview_state.scroll_offset.saturating_sub(4)
        }
        KeyCode::Char('>') => {
            app.preview_state.scroll_offset = app.preview_state.scroll_offset.saturating_add(4)
        }
        KeyCode::Char('-') => app.change_zoom(0.25),
        KeyCode::Char('=') => app.change_zoom(-0.25),
        KeyCode::Char('0') => app.change_zoom(0.0),
        KeyCode::Char('/') => app.mode = Mode::Search,
        KeyCode::Char('?') => {
            app.scroll = 0;
            app.mode = Mode::Help;
        }
        KeyCode::Char('f') => app.toggle_favourite(),
        KeyCode::Char('F') => app.toggle_view(View::Favourites),
        KeyCode::Char('R') => app.toggle_view(View::Recent),
        KeyCode::Char('x') => app.random_theme(),
        KeyCode::Char('r') => app.start_refresh(),
        KeyCode::Char('n' | 'N') => {
            app.config.hide_font_warning = true;
            app.save_config();
        }
        KeyCode::Tab if is_single_pane(app.preview_state.terminal_width) => {
            app.compact_preview = !app.compact_preview;
        }
        KeyCode::Esc if is_single_pane(app.preview_state.terminal_width) => {
            app.compact_preview = false;
        }
        KeyCode::Char(' ') => {
            if is_single_pane(app.preview_state.terminal_width) {
                app.compact_preview = true;
            }
            app.schedule_preview(true, true);
        }
        KeyCode::Char('p') => app.switch_immersive(true),
        KeyCode::Char('e') => app.prepare_editor(),
        KeyCode::Enter => app.prepare_review(Operation::Apply),
        KeyCode::Char('u') if mods.contains(KeyModifiers::CONTROL) => {
            app.prepare_review(Operation::HardRevert)
        }
        KeyCode::Char('U') => app.prepare_review(Operation::SoftRevert),
        KeyCode::Char('u') => app.prepare_review(Operation::Undo),
        _ => {}
    }
}
