//! The command rows (`c`): ids and commands of what is on screen, as
//! borderless full-width lines a terminal selection copies cleanly. Ids
//! and paths are `#` comment lines; a command is printed whole, exactly
//! as the verb gave it, or replaced with a comment if it cannot be
//! copied intact. `watch` runs none of them.
use crate::app::{App, View};
use crate::kb_state::Mode;
use crate::lines::more;
use crate::source::{Reply, field};
use crate::style;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::widgets::{Clear, Paragraph};
use serde_json::Value;

/// At most this many rows, the first and the last included.
pub const ROWS: usize = 10;

const HEAD: &str = "copy into a shell; watch never runs them · UPPERCASE words are placeholders";

/// The labels whose text is a command or a file to read.
const COMMANDS: [&str; 4] = ["next", "confirm", "accept", "read"];

/// One row's commands, in the verb's order; `read` names its file.
fn continuations(out: &mut Vec<String>, row: &Value) {
    for value in more(row) {
        let label = field(value, "label");
        if !COMMANDS.contains(&label) {
            continue;
        }
        if label == "read" {
            let path = field(value, "path");
            if !path.is_empty() {
                out.push(format!("# read  {path}"));
            }
        } else {
            out.push(field(value, "text").to_owned());
        }
    }
}

fn view_rows(answer: &Reply, out: &mut Vec<String>) {
    for row in &answer.rows {
        let mut own = Vec::new();
        continuations(&mut own, row);
        if own.is_empty() && field(row, "kind") != "guard" {
            continue;
        }
        out.push(format!("# {} {}", field(row, "kind"), field(row, "id")));
        if field(row, "kind") == "guard" {
            out.push(format!("# file  {}", field(row, "path")));
        }
        out.extend(own);
    }
}

/// The title and the lines, before wrapping.
pub fn rows(app: &App) -> (String, Vec<String>) {
    if app.mode == Mode::Kb {
        return kb_rows(app);
    }
    let mut out = Vec::new();
    let run = app.run().unwrap_or_default();
    out.push(format!("# run   {run}"));
    if app.view == View::Progress && app.map_visible() {
        let nodes = app.answer(View::Progress).map(crate::graph::nodes);
        let node = nodes
            .iter()
            .flatten()
            .find(|n| Some(n.id) == app.node.as_deref());
        if let Some(node) = node {
            out.push(format!("# step  {}", node.id));
            continuations(&mut out, node.row);
            let name = crate::say_step::name(node);
            return (format!("commands for step {name} · {HEAD}"), out);
        }
    }
    if let Some(answer) = app.answer(app.view).filter(|a| a.error.is_none()) {
        view_rows(answer, &mut out);
    }
    (format!("commands for {} · {HEAD}", app.view.name()), out)
}

fn kb_rows(app: &App) -> (String, Vec<String>) {
    let entry = app.kb_entry();
    let id = entry
        .as_ref()
        .map(|e| e.id.clone())
        .or_else(|| app.kb_scope().id().map(str::to_owned))
        .unwrap_or_default();
    let mut out = vec![format!("# record {id}")];
    if let Some(entry) = &entry
        && !entry.path.is_empty()
    {
        let line = entry.line.map(|n| format!(":{n}")).unwrap_or_default();
        out.push(format!("# file   {}{line}", entry.path));
    }
    let kind = entry.as_ref().map(|e| e.kind.as_str()).unwrap_or("project");
    if id.starts_with("code:") {
        out.push(format!("writfold kb uses {id}"));
    } else if kind != "cite" && !id.is_empty() {
        out.push(format!("writfold kb status {id}"));
        if kind == "decision" {
            out.push(format!("writfold kb why {id}"));
        }
        out.push(format!("writfold kb timeline {id}"));
    }
    (format!("commands for this record · {HEAD}"), out)
}

const RESIZE: &str = "# Line hidden: resize the terminal wider to copy it.";
const UNPRINTABLE: &str = "# Line hidden: text cannot be copied safely in a terminal.";

/// Break only between words. In particular, `shell_word` encodes a literal
/// apostrophe by closing the single quotes, escaping it, then reopening them.
fn words(line: &str) -> impl Iterator<Item = &str> {
    let mut quote = None;
    let mut escaped = false;
    line.split(move |c| {
        if escaped {
            escaped = false;
        } else if c == '\\' && quote != Some('\'') {
            escaped = true;
        } else if quote == Some(c) {
            quote = None;
        } else if quote.is_none() {
            if matches!(c, '\'' | '"') {
                quote = Some(c);
            }
            return c == ' ';
        }
        false
    })
}

/// Measure the same graphemes as Paragraph, which drops zero-cell symbols.
fn cells(text: &str) -> usize {
    ratatui::text::Span::raw(text)
        .styled_graphemes(ratatui::style::Style::default())
        .map(|g| crate::rail_text::width(g.symbol))
        .sum()
}

fn block(line: &str, width: usize, room: usize) -> Vec<String> {
    let hidden = |message: &str| vec![message.chars().take(width).collect()];
    if line.chars().any(|c| {
        c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') || crate::measure::cell(c) == 0
    }) {
        return hidden(UNPRINTABLE);
    }
    if cells(line) <= width {
        return vec![line.into()];
    }
    if line.starts_with('#') {
        return hidden(RESIZE);
    }
    let mut out = Vec::new();
    let mut row = String::new();
    let mut used = 0;
    let mut words = words(line).peekable();
    while let Some(word) = words.next() {
        let need = cells(word);
        let tail = if words.peek().is_some() { 2 } else { 0 };
        if used + 1 + need + tail > width && !row.is_empty() {
            out.push(format!("{row} \\"));
            row = "  ".into();
            used = 2;
        } else if !row.is_empty() {
            row.push(' ');
            used += 1;
        }
        if used + need + tail > width || out.len() >= room {
            return hidden(RESIZE);
        }
        row.push_str(word);
        used += need;
    }
    out.push(row);
    out
}

/// Lines no wider than `width` cells, with continuations between arguments.
pub fn wrap(lines: &[String], width: usize) -> Vec<String> {
    lines
        .iter()
        .flat_map(|line| block(line, width, ROWS - 2))
        .collect()
}

fn fitting(heights: impl Iterator<Item = usize>, room: usize) -> usize {
    let mut used = 0;
    heights
        .take_while(|height| {
            used += height;
            used <= room
        })
        .count()
}

/// Scroll by logical lines so neither edge can cut through a command.
fn page<'a>(blocks: &'a [Vec<String>], room: usize, scroll: &mut u16) -> &'a [Vec<String>] {
    let last = blocks.len() - fitting(blocks.iter().rev().map(Vec::len), room);
    *scroll = (*scroll).min(u16::try_from(last).unwrap_or(u16::MAX));
    let remaining = &blocks[usize::from(*scroll)..];
    let count = fitting(remaining.iter().map(Vec::len), room);
    &remaining[..count]
}

/// Replace the bottom rows of the frame with the command rows.
pub fn draw(frame: &mut Frame<'_>, app: &mut App) {
    let area = frame.area();
    let width = usize::from(area.width.saturating_sub(1));
    let (head, lines) = rows(app);
    let room = (ROWS - 2).min(usize::from(area.height.saturating_sub(4)));
    let blocks: Vec<_> = lines.iter().map(|line| block(line, width, room)).collect();
    let shown = page(&blocks, room, &mut app.commands_scroll);
    let more = if shown.len() < blocks.len() {
        "j/k scroll   any other key closes"
    } else {
        "any key closes"
    };
    let dim = style::style(app.look, crate::lines::Tone::Dim);
    let mut rows = vec![Line::styled(
        format!(
            " {}",
            crate::rail_text::clip(&head, width, crate::map_view::glyphs(app))
        ),
        style::style(app.look, crate::lines::Tone::Head),
    )];
    rows.extend(shown.iter().flatten().map(|l| Line::raw(format!(" {l}"))));
    rows.push(Line::styled(format!(" {more}"), dim));
    let height = u16::try_from(rows.len())
        .unwrap_or(u16::MAX)
        .min(area.height);
    let at = Rect::new(area.x, area.bottom() - height, area.width, height);
    frame.render_widget(Clear, at);
    frame.render_widget(Paragraph::new(rows).style(style::base(app.look)), at);
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod tests;
