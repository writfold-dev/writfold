use crate::console::Console;
use ratatui::{Frame, layout::Rect, style::Stylize, text::Line, widgets::Paragraph};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut rows = Vec::new();
    let mut line = String::new();
    let mut col = 0usize;
    for cluster in text.graphemes(true) {
        let cells = cluster.width();
        if cluster == "\n" || col.saturating_add(cells) > width {
            rows.push(std::mem::take(&mut line));
            col = 0;
        }
        if cluster != "\n" {
            line.push_str(cluster);
            col = col.saturating_add(cells);
        }
    }
    rows.push(line);
    rows
}

fn prompt(frame: &mut Frame, state: &Console, area: Rect) {
    let width = usize::from(area.width.saturating_sub(2));
    let before = wrap(state.draft.before(), width);
    let mut y = before.len().saturating_sub(1);
    let mut x = before.last().map_or(0, |s| s.width());
    let rows = wrap(state.draft.text(), width);
    if x == width
        || rows.get(y).is_some_and(|row| row.width() == x)
            && rows.get(y.saturating_add(1)).is_some()
            && !state
                .draft
                .text()
                .get(state.draft.before().len()..)
                .is_some_and(|rest| rest.starts_with('\n'))
    {
        x = 0;
        y = y.saturating_add(1);
    }
    let offset = y.saturating_add(1).saturating_sub(usize::from(area.height));
    let lines: Vec<_> = rows
        .into_iter()
        .skip(offset)
        .take(usize::from(area.height))
        .enumerate()
        .map(|(n, row)| {
            Line::from(vec![
                if n == 0 { "❯ ".green() } else { "  ".into() },
                row.into(),
            ])
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), area);
    let column = u16::try_from(x).unwrap_or_default().saturating_add(2);
    let row = u16::try_from(y.saturating_sub(offset)).unwrap_or_default();
    frame.set_cursor_position((area.x.saturating_add(column), area.y.saturating_add(row)));
}

pub fn paint(frame: &mut Frame, state: &mut Console) {
    let area = frame.area();
    let w = area.width;
    let h = area.height;
    if w < 12 || h < 8 {
        frame.render_widget("Resize · ^C exits", area);
        return;
    }
    let rows = wrap(state.draft.text(), usize::from(w.saturating_sub(2)));
    let height = u16::try_from(rows.len().saturating_add(1))
        .unwrap_or(4)
        .min(4);
    let top = h.saturating_sub(height).saturating_sub(3);
    let body = Rect::new(0, 1, w, top.saturating_sub(1));
    let row = |y| Rect::new(0, y, w, 1);
    let status = if let Some(reading) = &state.reading {
        let lines = wrap(&reading.text, usize::from(w));
        let count = lines.len();
        state.page = usize::from(body.height);
        state.last = count.saturating_sub(state.page);
        state.scroll = state.scroll.min(state.last);
        let shown = lines
            .into_iter()
            .skip(state.scroll)
            .take(state.page)
            .map(Line::from)
            .collect::<Vec<_>>();
        let bottom = state.scroll.saturating_add(shown.len());
        frame.render_widget(Paragraph::new(shown), body);
        format!("Core exit {} · {bottom}/{count} · PgUp/PgDn", reading.exit)
    } else {
        "Reading Core…".to_owned()
    };
    frame.render_widget(
        Line::from(vec![
            "● ".cyan(),
            status.into(),
            format!("  {}", state.title).bold(),
        ]),
        row(0),
    );
    frame.render_widget("─".repeat(usize::from(w)).dark_gray(), row(top));
    prompt(frame, state, Rect::new(0, top.saturating_add(1), w, height));
    frame.render_widget(
        format!("╭─ read-only · {}", state.run).cyan(),
        row(h.saturating_sub(2)),
    );
    let hint = if state.notice.is_empty() {
        "╰─ /packet /plan /gates /find TEXT /profile NAME /quit".into()
    } else {
        state.notice.yellow()
    };
    frame.render_widget(hint, row(h.saturating_sub(1)));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_width_and_combining_marks_survive_wrap() {
        assert_eq!(wrap("a界b\na\u{301}界", 3), ["a界", "b", "a\u{301}界"]);
    }
}
