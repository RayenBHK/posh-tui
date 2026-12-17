pub mod help;

use crate::app::{App, Review};
use crate::ui::utilities::cells;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Text};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use ratatui::Frame;

// At the minimum there is room for both review actions, a heading, and
// several body rows. A smaller viewport cannot confirm a shell change.
const MIN_WIDTH: u16 = 32;
const MIN_HEIGHT: u16 = 8;

pub(crate) fn has_room(width: u16, height: u16) -> bool {
    width >= MIN_WIDTH && height >= MIN_HEIGHT
}

fn popup(area: Rect) -> Rect {
    let x = u16::from(area.width >= MIN_WIDTH + 4) * 2;
    let y = u16::from(area.height >= MIN_HEIGHT + 4) * 2;
    Rect::new(
        area.x + x,
        area.y + y,
        area.width - 2 * x,
        area.height - 2 * y,
    )
}

fn dialog<'a>(
    frame: &mut Frame,
    title: &str,
    body: impl IntoIterator<Item = &'a str>,
    actions: &str,
    scroll: &mut usize,
) -> usize {
    let popup = popup(frame.area());
    let mut block = Block::default()
        .borders(Borders::ALL)
        .title(cells::prefix(title, usize::from(popup.width - 2)));
    let inner = block.inner(popup);
    let body_height = inner.height - u16::from(!actions.is_empty());
    let page = usize::from(body_height);
    let rows: Vec<&str> = body
        .into_iter()
        .flat_map(|line| cells::wrap(line, usize::from(inner.width)))
        .collect();
    let max = rows.len().saturating_sub(page);
    *scroll = (*scroll).min(max);
    let end = (*scroll + page).min(rows.len());
    if max > 0 {
        block = block.title_bottom(
            Line::raw(format!(" {}-{end}/{} ", *scroll + 1, rows.len())).right_aligned(),
        );
    }
    frame.render_widget(Clear, popup);
    frame.render_widget(block, popup);
    frame.render_widget(
        Paragraph::new(Text::from(
            rows[*scroll..end]
                .iter()
                .copied()
                .map(Line::raw)
                .collect::<Vec<_>>(),
        )),
        Rect::new(inner.x, inner.y, inner.width, body_height),
    );
    if !actions.is_empty() {
        frame.render_widget(
            Paragraph::new(actions).style(Style::default().add_modifier(Modifier::BOLD)),
            Rect::new(inner.x, inner.y + body_height, inner.width, 1),
        );
    }
    page
}

fn safe(text: &str) -> String {
    text.chars()
        .filter(|ch| *ch == '\n' || !ch.is_control())
        .collect()
}

pub fn review(frame: &mut Frame, app: &mut App) {
    app.dialog_rows = match &app.review {
        Review::Idle => 0,
        Review::Preparing { label, .. } => dialog(
            frame,
            label,
            ["Preparing the shell change…"],
            " Esc: cancel",
            &mut app.scroll,
        ),
        Review::Committing { label, .. } => dialog(
            frame,
            label,
            ["Saving the reviewed shell change…"],
            "",
            &mut app.scroll,
        ),
        Review::Ready(review) => {
            let plan = &review.plan;
            let title = if app.dry_run {
                format!(" Dry run · {} ", plan.label)
            } else {
                format!(" {} ", plan.label)
            };
            let heading = format!(" {} · {}", review.shell, plan.target.resolved.display());
            let link = (plan.target.logical != plan.target.resolved)
                .then(|| format!(" Linked from {}", plan.target.logical.display()));
            let summary = if app.dry_run {
                " Simulation only"
            } else {
                " Previous state is kept in shell recovery history."
            };
            let heading = safe(&heading);
            let link = link.as_deref().map(safe);
            let notice = plan.notice.as_deref().map(safe);
            let body = heading
                .lines()
                .chain(link.iter().flat_map(|text| text.lines()))
                .chain([summary])
                .chain(notice.iter().flat_map(|text| text.lines()))
                .chain([""])
                .chain(review.details.lines());
            let actions = if app.dry_run {
                let full = " Enter: close dry run   Esc: cancel";
                if full.len() <= usize::from(popup(frame.area()).width - 2) {
                    full
                } else {
                    " Enter: close   Esc: cancel"
                }
            } else {
                " Enter: confirm   Esc: cancel"
            };
            app.review_can_confirm = true;
            dialog(frame, &title, body, actions, &mut app.scroll)
        }
    };
}

pub fn message(frame: &mut Frame, app: &mut App) {
    let title = if app.message_is_err {
        " Error "
    } else {
        " Result "
    };
    let message = safe(&app.message);
    app.dialog_rows = dialog(
        frame,
        title,
        message.lines(),
        " Esc: close   Up/Down: scroll",
        &mut app.scroll,
    );
}
