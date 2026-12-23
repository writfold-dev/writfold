//! The rows of the background tasks, under the agents' (#989):
//!
//! ```text
//!   ○ task 1  npm run dev -- --port 4010              running 4m · 214 lines
//!       Local: http://localhost:4010/
//!   ✗ task 3  exit 101 · cargo bench --bench resolve      ran 3m · 96 lines
//! ```
//!
//! The state is said in words, so no colour has to be seen. The command is
//! cut first, then the word `lines` goes, then the count, in every row
//! alike. Everything a task
//! wrote is untrusted: escape sequences are taken out and what is left is
//! escaped.
use super::cells;
use crate::{
    decide::escape,
    layout::{self, Room},
    line::{Fill, Line, Tone},
    picker::Item,
    scene::Scene,
    working::lasted,
};
use writfold_harness::event::TaskLine;

/// The most task rows shown; the rest share one count line.
pub const TASK_ROWS: usize = 4;
/// The least cells the command keeps before the right end gives way.
const COMMAND: usize = 16;

/// `text` as a terminal would leave it on its line, less every escape
/// sequence: then escaped, so no control byte is left to act.
pub(crate) fn plain(text: &str) -> String {
    let shown = text
        .rsplit('\r')
        .find(|part| !part.is_empty())
        .unwrap_or("");
    let mut out = String::new();
    let mut letters = shown.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '\x1b' => match letters.next() {
                // CSI: parameters, then one final byte.
                Some('[') => {
                    letters.find(|c| ('@'..='~').contains(c));
                }
                // OSC and its kind: up to BEL or ESC backslash.
                Some(']' | 'P' | '_' | '^' | 'X') => {
                    while let Some(c) = letters.next() {
                        if c == '\x07' {
                            break;
                        }
                        if c == '\x1b' {
                            letters.next();
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\t' => out.push(' '),
            c => out.push(c),
        }
    }
    escape(out.trim_end())
}

/// An age that moves once a minute, so an idle session is not repainted
/// each second.
pub fn age(seconds: u64) -> String {
    if seconds < 60 {
        return "<1m".to_owned();
    }
    let whole = lasted((seconds - seconds % 60).saturating_mul(1_000));
    whole.trim_end_matches(" 00s").to_owned()
}

/// What stands in a row before its command.
fn head(task: &TaskLine, focused: bool) -> Line {
    let mut line = Line::new(Tone::Accent, if focused { "❯ " } else { "  " });
    // Red is for a failure alone; what ended as it was meant to is neutral.
    let (glyph, tone) = match &task.ended {
        None => ("○ ", Tone::Faint),
        Some((true, _)) => ("● ", Tone::Dim),
        Some((false, _)) => ("✗ ", Tone::Bad),
    };
    line.push(tone, glyph);
    line.push(Tone::Amber, &format!("task {}  ", task.id));
    if let Some((_, how)) = &task.ended {
        line.push(tone, how);
        line.push(Tone::Faint, " · ");
    }
    line
}

/// The forms of a row's right end, the longest first. `digits` is the width
/// of the widest line count, so the counts line up.
fn right(task: &TaskLine, digits: usize) -> [String; 3] {
    let state = if task.ended.is_some() {
        "ran"
    } else {
        "running"
    };
    let since = format!("{state} {}", age(task.age_s));
    let count = task.lines;
    let word = if count == 1 { "line" } else { "lines" };
    [
        format!("{since} · {count:>digits$} {word:<5}"),
        format!("{since} · {count:>digits$}"),
        since,
    ]
}

/// The longest form that leaves every row's command its cells: one for all
/// rows, so no row says less than the others.
fn form(tasks: &[TaskLine], digits: usize, room: Room) -> usize {
    let needs = |task: &TaskLine| {
        let left = cells(&head(task, false).text, room).saturating_add(COMMAND + 2);
        let fits = |end: &String| left.saturating_add(cells(end, room)) <= room.width;
        right(task, digits).iter().position(fits).unwrap_or(2)
    };
    tasks.iter().map(needs).max().unwrap_or(0)
}

fn row(task: &TaskLine, (focused, digits, form): (bool, usize, usize), room: Room) -> Line {
    let mut line = head(task, focused);
    let head = cells(&line.text, room);
    let end = right(task, digits)
        .into_iter()
        .nth(form)
        .unwrap_or_default();
    let width = room
        .width
        .saturating_sub(head)
        .saturating_sub(cells(&end, room) + 2);
    let command = layout::fit(&escape(&task.command), Room { width, ..room });
    line.push(Tone::Dim, &command);
    let gap = (room.width)
        .saturating_sub(cells(&line.text, room))
        .saturating_sub(cells(&end, room));
    line.push(Tone::Plain, &" ".repeat(gap));
    line.push(Tone::Dim, &end);
    let line = layout::fit_line(line, room);
    if focused {
        line.filled(Fill::Focus)
    } else {
        line
    }
}

/// The last line a task wrote, under its row.
fn last(task: &TaskLine, room: Room) -> Option<Line> {
    let text = plain(&task.last).trim_start().to_owned();
    let line = Line::new(Tone::Faint, format!("      {text}"));
    (!text.is_empty()).then(|| layout::fit_line(line, room))
}

/// The task rows, and which task each is (none for a count or a note).
pub(super) fn rows(
    scene: &Scene,
    room: Room,
    focus: Option<Item>,
) -> (Vec<Line>, Vec<Option<Item>>) {
    let at = (scene.tasks.iter())
        .position(|task| focus == Some(Item::Task(task.id)))
        .unwrap_or(0);
    let first = at
        .saturating_add(1)
        .saturating_sub(TASK_ROWS)
        .min(scene.tasks.len().saturating_sub(TASK_ROWS));
    let counts = scene.tasks.iter().map(|task| task.lines.to_string().len());
    let digits = counts.max().unwrap_or(0);
    let (mut out, mut hits) = (Vec::new(), Vec::new());
    let form = form(&scene.tasks, digits, room);
    for task in scene.tasks.iter().skip(first).take(TASK_ROWS) {
        let item = Item::Task(task.id);
        out.push(row(task, (focus == Some(item), digits, form), room));
        hits.push(Some(item));
        if let Some(line) = last(task, room) {
            out.push(line);
            hits.push(Some(item));
        }
    }
    let mut note = |text: String| {
        out.push(layout::fit_line(Line::new(Tone::Dim, text), room));
        hits.push(None);
    };
    let folded = scene.tasks.len().saturating_sub(TASK_ROWS);
    if folded > 0 {
        note(format!("    + {folded} more tasks · ↓ moves through them"));
    }
    if let Some(woken) = scene.unwoken {
        let times = if woken == 1 { "time" } else { "times" };
        let spent = format!("Writfold has woken {woken} {times}");
        let next = "it tells the model with your next prompt";
        let whole = format!("    {spent} · {next}");
        if cells(&whole, room) <= room.width {
            note(whole);
        } else {
            note(format!("    {spent}"));
            note(format!("    {next}"));
        }
    }
    (out, hits)
}

#[cfg(test)]
mod tests;
