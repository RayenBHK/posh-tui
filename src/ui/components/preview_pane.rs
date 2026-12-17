use crate::app::{App, PreviewStatus};
use crate::ui::utilities::cells;
use ratatui::{
    layout::Rect,
    style::{Color, Style},
    text::{Line, Text},
    widgets::{Block, Borders, Paragraph, Wrap},
    Frame,
};

pub(crate) fn draw_preview(frame: &mut Frame, app: &mut App, area: Rect) {
    let title = app
        .selected_theme()
        .map(|theme| format!(" preview: {} ", theme.name))
        .unwrap_or_else(|| " preview ".to_owned());
    let mut block = Block::default().borders(Borders::ALL);
    let inner = block.inner(area);
    let columns = usize::from(inner.width);
    block = block.title(cells::prefix(&title, columns));

    let mut position = String::new();
    let mut display = format!(" {} simulated cols ", app.preview_columns());
    if !matches!(app.preview_state.status, PreviewStatus::Ready { .. }) {
        app.preview_state.scroll_offset = 0;
    }
    let content = match &app.preview_state.status {
        PreviewStatus::Ready {
            text,
            revision,
            fallback,
            ..
        } => {
            debug_assert_eq!(revision.len(), 64);
            let visible = text.lines.iter().take(usize::from(inner.height));
            let total = visible.clone().map(cells::line_width).max().unwrap_or(0);
            let offset = app
                .preview_state
                .scroll_offset
                .min(total.saturating_sub(columns));
            app.preview_state.scroll_offset = offset;
            if total > columns {
                position = format!(" {}-{}/{total} ", offset + 1, offset + columns);
            }
            if *fallback {
                display.push_str("Bash fallback ");
                if cells::width(&display) + cells::width(&position) > columns {
                    display = " Bash fallback ".to_owned();
                }
            }
            Paragraph::new(Text::from(
                visible
                    .map(|line| cells::window(line, offset, columns))
                    .collect::<Vec<_>>(),
            ))
        }
        PreviewStatus::Idle => {
            let message = match app.selected_theme() {
                None => "No theme selected",
                Some(theme) if app.offline && !app.local_themes.contains(&theme.id()) => {
                    "Theme file unavailable offline. Press r to retry."
                }
                Some(_) => "Space: preview  p: immersive",
            };
            Paragraph::new(message).wrap(Wrap { trim: true })
        }
        PreviewStatus::Loading => Paragraph::new("Loading preview…"),
        PreviewStatus::Failed(error) => Paragraph::new(error.as_str())
            .style(Style::default().fg(Color::Red))
            .wrap(Wrap { trim: false }),
    };
    if cells::width(&display) + cells::width(&position) <= columns {
        block = block.title_bottom(display);
    }
    if !position.is_empty() {
        block = block.title_bottom(Line::raw(position).right_aligned());
    }
    frame.render_widget(block, area);
    frame.render_widget(content, inner);
}
