use crate::app::{App, Mode};
use crate::ui::components::{preview_pane, theme_list};
use ratatui::{layout::Rect, Frame};

const BORDERS: u16 = 2;
// Leave 20 cells for a theme row after the selection marker and borders.
const LIST_MIN: u16 = 20 + 2 + BORDERS;
// Leave room for a prompt containing a directory, branch and short status.
const PROMPT_MIN: u16 = 46 + BORDERS;

fn list_width(columns: u16) -> Option<u16> {
    let extra = columns.checked_sub(LIST_MIN + PROMPT_MIN)?;
    Some((LIST_MIN + extra / 4).min(40))
}

pub(crate) fn is_single_pane(columns: u16) -> bool {
    list_width(columns).is_none()
}

pub(crate) fn preview_width(columns: u16) -> u16 {
    (columns - list_width(columns).unwrap_or_default()).saturating_sub(BORDERS)
}

pub(crate) fn draw_main(frame: &mut Frame, app: &mut App, area: Rect) {
    if let Some(width) = list_width(area.width) {
        let list = Rect::new(area.x, area.y, width, area.height);
        let preview = Rect::new(area.x + width, area.y, area.width - width, area.height);
        theme_list::draw_list(frame, app, list);
        preview_pane::draw_preview(frame, app, preview);
    } else if app.compact_preview && app.mode != Mode::Search {
        preview_pane::draw_preview(frame, app, area);
    } else {
        theme_list::draw_list(frame, app, area);
    }
}
