pub mod help;

use crate::app::{App, Review};
use ratatui::layout::Rect;
use ratatui::text::{Line, Text};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};
use ratatui::Frame;

pub fn dialog(frame: &mut Frame, title: &str, body: Text<'_>, footer: &str, scroll: &mut u16) {
    let area = frame.area();
    let margin = if area.width >= 40 && area.height >= 12 {
        2
    } else {
        0
    };
    let popup = Rect::new(
        area.x + margin,
        area.y + margin,
        area.width.saturating_sub(2 * margin),
        area.height.saturating_sub(2 * margin),
    );
    frame.render_widget(Clear, popup);
    let block = Block::default()
        .borders(Borders::ALL)
        .title(title.to_owned());
    let inner = block.inner(popup);
    frame.render_widget(block, popup);
    if inner.is_empty() {
        return;
    }
    let body_area = Rect::new(
        inner.x,
        inner.y,
        inner.width,
        inner.height.saturating_sub(1),
    );
    let p = Paragraph::new(body).wrap(Wrap { trim: false });
    let max = p
        .line_count(body_area.width)
        .saturating_sub(usize::from(body_area.height));
    *scroll = (*scroll).min(u16::try_from(max).unwrap_or(u16::MAX));
    frame.render_widget(p.scroll((*scroll, 0)), body_area);
    frame.render_widget(
        Paragraph::new(footer),
        Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1),
    );
}

fn safe(text: &str) -> String {
    text.chars()
        .filter(|ch| *ch == '\n' || !ch.is_control())
        .collect()
}

pub fn review(frame: &mut Frame, app: &mut App) {
    app.review_can_confirm = frame.area().width >= 33 && frame.area().height >= 8;
    let footer = if app.review_can_confirm {
        if app.dry_run {
            " Enter: close dry run   Esc: cancel"
        } else {
            " Enter: confirm   Esc: cancel   ↑↓: diff"
        }
    } else {
        " Resize or Esc"
    };
    match &app.review {
        Review::Idle => {}
        Review::Preparing { label, .. } => dialog(
            frame,
            label,
            Text::raw("Preparing the shell change…"),
            " Esc: cancel",
            &mut app.scroll,
        ),
        Review::Committing { label, .. } => dialog(
            frame,
            label,
            Text::raw("Saving the reviewed shell change…"),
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
            let path = safe(&plan.target.resolved.display().to_string());
            let heading = format!(" {} · {}", review.shell, path);
            let mut lines = vec![Line::from(heading)];
            if plan.target.logical != plan.target.resolved {
                lines.push(Line::from(format!(
                    " Linked from {}",
                    safe(&plan.target.logical.display().to_string())
                )));
            }
            lines.push(Line::from(if app.dry_run {
                " Simulation only"
            } else {
                " Previous state is kept in shell recovery history."
            }));
            if let Some(notice) = &plan.notice {
                lines.push(Line::from(safe(notice)));
            }
            lines.push(Line::from(""));
            lines.extend(review.details.lines().map(Line::from));
            dialog(frame, &title, Text::from(lines), footer, &mut app.scroll);
        }
    }
}

pub fn message(frame: &mut Frame, app: &mut App) {
    let title = if app.message_is_err {
        " Error "
    } else {
        " Result "
    };
    dialog(
        frame,
        title,
        Text::raw(safe(&app.message)),
        " Esc: close   ↑↓: scroll",
        &mut app.scroll,
    );
}
