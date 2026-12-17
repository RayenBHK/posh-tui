use crate::app::ImmKind;
use crate::ui::utilities::ansi::ansi_to_text;
use crate::ui::utilities::cells;
use ratatui::{
    layout::Rect,
    style::{Color, Style},
    text::{Line, Span, Text},
    widgets::{Block, Paragraph},
    Frame,
};

pub(crate) fn draw_immersive(frame: &mut Frame, app: &mut crate::app::App) {
    let area = frame.area();
    if area.height < 4 || area.width == 0 {
        return;
    }

    // full black background
    frame.render_widget(
        Block::default().style(Style::default().bg(Color::Black)),
        area,
    );

    // top hint bar — 1 line
    let theme_name = app
        .preview_theme()
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "unknown".to_string());

    let actions = " Esc: back  Ctrl+A: apply  ";
    let columns = usize::from(area.width);
    let name = cells::prefix(&theme_name, columns.saturating_sub(cells::width(actions)));
    let hint_suffix = "  Enter: run  help: commands";
    let mut hint = Line::from(vec![
        Span::styled(actions, Style::default().fg(Color::Yellow)),
        Span::styled(name, Style::default().fg(Color::Green)),
    ]);
    if hint.width() + hint_suffix.len() <= columns {
        hint.spans
            .push(Span::styled(hint_suffix, Style::default().fg(Color::Gray)));
    }
    let hint_area = Rect {
        x: area.x,
        y: area.y,
        width: area.width,
        height: 1,
    };
    frame.render_widget(
        Paragraph::new(hint).style(Style::default().bg(Color::Black)),
        hint_area,
    );

    // separator under hint
    let sep1_area = Rect {
        x: area.x,
        y: area.y + 1,
        width: area.width,
        height: 1,
    };
    frame.render_widget(
        Paragraph::new("─".repeat(area.width as usize))
            .style(Style::default().fg(Color::DarkGray).bg(Color::Black)),
        sep1_area,
    );

    // input line pinned at very bottom
    let cursor_char = if app.immersive_state.imm_cursor_tick < 30 {
        "█"
    } else {
        " "
    };
    let prompt = "> ";
    let input = cells::suffix(
        &app.immersive_state.imm_input,
        columns.saturating_sub(cells::width(prompt) + cells::width(cursor_char)),
    );
    let input_line = format!("{prompt}{input}{cursor_char}");
    let input_area = Rect {
        x: area.x,
        y: area.y + area.height.saturating_sub(1),
        width: area.width,
        height: 1,
    };
    frame.render_widget(
        Paragraph::new(input_line).style(Style::default().fg(Color::Green).bg(Color::Black)),
        input_area,
    );

    // separator above input
    let sep2_area = Rect {
        x: area.x,
        y: area.y + area.height.saturating_sub(2),
        width: area.width,
        height: 1,
    };
    frame.render_widget(
        Paragraph::new("─".repeat(area.width as usize))
            .style(Style::default().fg(Color::DarkGray).bg(Color::Black)),
        sep2_area,
    );

    // shell history area — between the two separators
    let history_area = Rect {
        x: area.x,
        y: area.y + 2,
        width: area.width,
        height: area.height.saturating_sub(4), // hint + sep1 + sep2 + input
    };

    // build all lines from history
    let mut all_lines: Vec<Line<'static>> = Vec::new();

    for entry in &app.immersive_state.imm_history {
        match entry.kind {
            ImmKind::Prompt => {
                // render the actual oh-my-posh ANSI prompt
                let parsed = ansi_to_text(&entry.content);
                for line in parsed.lines {
                    all_lines.push(line);
                }
            }
            ImmKind::Input => {
                // show what was typed, indented with a dim arrow
                all_lines.push(Line::from(vec![
                    Span::styled("> ", Style::default().fg(Color::Green).bg(Color::Black)),
                    Span::styled(
                        entry.content.clone(),
                        Style::default().fg(Color::White).bg(Color::Black),
                    ),
                ]));
            }
            ImmKind::Output => {
                // parse ANSI in output too (ls colors, git colors etc.)
                let parsed = ansi_to_text(&entry.content);
                for line in parsed.lines {
                    // ensure bg is black
                    let styled: Vec<Span<'static>> = line
                        .spans
                        .into_iter()
                        .map(|s| Span::styled(s.content, s.style.bg(Color::Black)))
                        .collect();
                    all_lines.push(Line::from(styled));
                }
            }
        }
    }

    match &app.preview_state.status {
        crate::app::PreviewStatus::Loading => all_lines.push(Line::from("Loading preview…")),
        crate::app::PreviewStatus::Failed(error) => all_lines.push(Line::from(error.clone())),
        crate::app::PreviewStatus::Ready { fallback: true, .. } => {
            all_lines.push(Line::from("Preview uses Bash fallback"))
        }
        _ => {}
    }

    // always scroll to show latest lines — like a real terminal
    let visible_h = history_area.height as usize;
    let skip = all_lines.len().saturating_sub(visible_h);
    let visible: Vec<Line<'static>> = all_lines
        .iter()
        .skip(skip)
        .map(|line| cells::window(line, 0, columns))
        .collect();

    frame.render_widget(
        Paragraph::new(Text::from(visible))
            .style(Style::default().fg(Color::White).bg(Color::Black)),
        history_area,
    );
}
