use ratatui::text::{Line, Span};
use std::borrow::Cow;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub fn width(text: &str) -> usize {
    if text.is_ascii() {
        text.len()
    } else {
        text.graphemes(true).map(UnicodeWidthStr::width).sum()
    }
}

pub fn prefix(text: &str, columns: usize) -> &str {
    if text.is_ascii() {
        return &text[..text.len().min(columns)];
    }
    let mut cells = 0;
    let end = text
        .grapheme_indices(true)
        .find_map(|(index, grapheme)| {
            cells += grapheme.width();
            (cells > columns).then_some(index)
        })
        .unwrap_or(text.len());
    &text[..end]
}

pub fn suffix(text: &str, columns: usize) -> &str {
    let mut remaining = columns;
    for (index, grapheme) in text.grapheme_indices(true).rev() {
        let cells = grapheme.width();
        if cells > remaining {
            return &text[index + grapheme.len()..];
        }
        remaining -= cells;
    }
    text
}

// Preserve whitespace and every printable grapheme when a path or diff wraps.
// Callers provide room for at least one wide grapheme.
pub fn wrap(text: &str, columns: usize) -> impl Iterator<Item = &str> {
    let mut next = Some(text);
    let ascii = text.is_ascii();
    std::iter::from_fn(move || {
        let line = next.take()?;
        if columns == 0 {
            return Some("");
        }
        let end = if ascii {
            line.len().min(columns)
        } else {
            let mut cells = 0;
            line.grapheme_indices(true)
                .find(|(index, grapheme)| {
                    cells += grapheme.width();
                    *index != 0 && cells > columns
                })
                .map_or(line.len(), |(index, _)| index)
        };
        let (visible, rest) = line.split_at(end);
        next = (!rest.is_empty()).then_some(rest);
        Some(visible)
    })
}

fn contents<'a>(line: &'a Line<'_>) -> Cow<'a, str> {
    match line.spans.as_slice() {
        [span] => Cow::Borrowed(&span.content),
        spans => Cow::Owned(spans.iter().map(|span| span.content.as_ref()).collect()),
    }
}

pub fn line_width(line: &Line<'_>) -> usize {
    width(&contents(line))
}

pub fn window(line: &Line<'_>, offset: usize, columns: usize) -> Line<'static> {
    let text = contents(line);
    let end = offset.saturating_add(columns);
    let mut spans = line
        .spans
        .iter()
        .scan(0, |bytes, span| {
            *bytes += span.content.len();
            Some((*bytes, span.style))
        })
        .peekable();
    let mut result = Vec::new();
    let mut start = 0;
    for (index, grapheme) in text.grapheme_indices(true) {
        let next = start + grapheme.width();
        if next > end {
            break;
        }
        if next > offset && next > start {
            if start < offset {
                // Leave room for the visible cells of a partially clipped glyph.
                result.push(Span::raw(" ".repeat(next - offset)));
            } else {
                while spans.peek().is_some_and(|(end, _)| *end <= index) {
                    spans.next();
                }
                let style = spans.peek().map(|(_, style)| *style).unwrap_or_default();
                result.push(Span::styled(grapheme.to_owned(), style));
            }
        }
        start = next;
    }
    Line::from(result).style(line.style)
}

pub fn pop_grapheme(text: &mut String) {
    if let Some((index, _)) = text.grapheme_indices(true).next_back() {
        text.truncate(index);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::Color;

    #[test]
    fn window_keeps_a_joined_emoji_together_across_styles() {
        let line = Line::from(vec![
            Span::styled("👩", Color::Green),
            Span::styled("\u{200d}💻z", Color::Yellow),
        ]);
        assert_eq!(line_width(&line), 3);
        assert_eq!(
            window(&line, 0, 2).spans,
            vec![Span::styled("👩‍💻", Color::Green)]
        );
        assert!(window(&line, 0, 1).spans.is_empty());
        assert_eq!(
            window(&line, 1, 2).spans,
            vec![Span::raw(" "), Span::styled("z", Color::Yellow)]
        );
    }
}
