use crate::app::{App, Mode};
use crossterm::event::KeyCode;

pub(super) fn handle_search(app: &mut App, key: KeyCode) {
    match key {
        KeyCode::Esc => {
            app.mode = Mode::Normal;
            app.apply_search(String::new());
        }
        KeyCode::Enter => app.mode = Mode::Normal,
        KeyCode::Backspace => {
            let mut query = app.search_state.search_query.clone();
            crate::ui::utilities::cells::pop_grapheme(&mut query);
            app.apply_search(query);
        }
        KeyCode::Char(c) => {
            let mut query = app.search_state.search_query.clone();
            query.push(c);
            app.apply_search(query);
        }
        KeyCode::Down => app.move_by(1),
        KeyCode::Up => app.move_by(-1),
        _ => {}
    }
}
