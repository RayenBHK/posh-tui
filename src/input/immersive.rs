use crate::app::App;
use crate::core::shell_plan::Operation;
use crossterm::event::{KeyCode, KeyModifiers};

pub(super) fn handle_immersive(app: &mut App, key: KeyCode, mods: KeyModifiers) {
    match key {
        KeyCode::Esc => app.switch_immersive(false),
        KeyCode::Char('a') if mods.contains(KeyModifiers::CONTROL) => {
            app.prepare_review(Operation::Apply)
        }
        KeyCode::Enter => app.imm_submit(),
        KeyCode::Backspace => app.imm_backspace(),
        KeyCode::Char(c) if !mods.contains(KeyModifiers::CONTROL) => app.imm_push(c),
        _ => {}
    }
}
