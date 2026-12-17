use crate::app::{App, Mode};
use crate::ui::{screens::main_screen::is_single_pane, utilities::cells};
use ratatui::{
    layout::Rect,
    style::{Color, Style},
    text::{Line, Text},
    widgets::Paragraph,
    Frame,
};

pub(crate) fn rows(app: &App, height: u16) -> u16 {
    let notices = u16::from(app.config_warning.is_some())
        + u16::from(app.catalogue_notice.is_some())
        + u16::from(!app.config.hide_font_warning);
    // Reserve three rows for search, three for the browser and one for keys.
    1 + notices.min(height.saturating_sub(7))
}

pub(crate) fn draw_statusbar(frame: &mut Frame, app: &App, area: Rect) {
    let keys: &[&str] = match app.mode {
        Mode::Search => &[
            "Esc: clear  Up/Down: select  Enter: browse",
            "Esc: clear  Enter: browse",
        ],
        _ if is_single_pane(area.width) && app.compact_preview => &[
            "?: help  Tab: list  </>: scroll  Enter: apply  p: immersive",
            "?: help  Tab: list  Enter: apply",
        ],
        _ if is_single_pane(area.width) => &[
            "?: help  Tab: preview  /: search  Enter: apply  q: quit",
            "?: help  Tab: preview  Enter: apply",
            "?: help  Tab: pane  Enter: apply",
        ],
        _ => &[
            "?: help  /: search  Enter: apply  Space: preview  p: immersive  q: quit",
            "?: help  /: search  Enter: apply  Space: preview  q: quit",
        ],
    };
    let width = usize::from(area.width);
    let keys = keys
        .iter()
        .find(|keys| cells::width(keys) <= width)
        .unwrap_or(&keys[0]);
    let lines = [
        app.config_warning.as_deref(),
        app.catalogue_notice.as_deref(),
        (!app.config.hide_font_warning).then_some("Nerd Font recommended. N: dismiss"),
    ]
    .into_iter()
    .flatten()
    .take(usize::from(area.height.saturating_sub(1)))
    .map(|line| {
        Line::raw(cells::prefix(
            line.lines().next().unwrap_or_default(),
            width,
        ))
    })
    .chain([Line::raw(cells::prefix(keys, width))])
    .collect::<Vec<_>>();
    frame.render_widget(
        Paragraph::new(Text::from(lines)).style(Style::default().fg(Color::Gray)),
        area,
    );
}
