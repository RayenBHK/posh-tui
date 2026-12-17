use crate::app::{App, View};
use crate::ui::utilities::cells;
use ratatui::{
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap},
    Frame,
};

pub(crate) fn draw_list(frame: &mut Frame, app: &App, area: Rect) {
    let visible = app.visible_themes();
    let total = visible.len();
    let title = match app.theme_state.view {
        View::All => format!(" themes ({total}) "),
        View::Favourites => format!(" favs ({total}) "),
        View::Recent => format!(" recent ({total}) "),
    };
    let block = Block::default().borders(Borders::ALL).title(title);
    if total == 0 {
        let message = if app.refresh.is_some() && app.theme_state.themes.is_empty() {
            "Loading themes…"
        } else if app.theme_state.themes.is_empty() && app.catalogue_notice.is_some() {
            "Could not load themes. Press r to retry."
        } else if !app.search_state.search_query.is_empty() {
            "No matching themes"
        } else {
            match app.theme_state.view {
                View::All => "No themes. Press r to retry.",
                View::Recent => "No recent themes",
                View::Favourites => "No favourites",
            }
        };
        frame.render_widget(
            Paragraph::new(message)
                .wrap(Wrap { trim: true })
                .block(block),
            area,
        );
        return;
    }
    let list = List::new(visible.map(|t| {
        let id = t.id();
        let unavailable = app.offline && !app.local_themes.contains(&id);
        let applied = app.theme_state.active.as_ref() == Some(&id);
        let favourite = app.config.favourites.contains(&t.name);
        let mut markers = String::new();
        if applied {
            markers.push('A');
        }
        if favourite {
            markers.push('F');
        }
        if unavailable {
            markers.push('!');
        }
        let markers = if markers.is_empty() {
            String::new()
        } else {
            format!("[{markers}] ")
        };
        // Leave room for the selection marker and the state labels.
        let columns = usize::from(area.width.saturating_sub(4)).saturating_sub(markers.len());
        let row = ListItem::new(format!("{markers}{}", cells::prefix(&t.name, columns)));
        if unavailable {
            row.style(Style::default().fg(Color::Gray))
        } else {
            row
        }
    }))
    .block(block)
    .highlight_style(
        Style::default()
            .fg(Color::Black)
            .bg(Color::Green)
            .add_modifier(Modifier::BOLD),
    )
    .highlight_symbol("> ");
    let mut state = ListState::default().with_selected(app.theme_state.selected);
    frame.render_stateful_widget(list, area, &mut state);
}
