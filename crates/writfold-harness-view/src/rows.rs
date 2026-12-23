//! The agent rows under the status box (#947): who, what it is doing now,
//! and at the right edge its requests, its time and its tokens.
//!
//! ```text
//!   ● main          waiting on 2 agents                      4m 12s · 19.4k tokens
//!     ○ reviewer    Read(src/config.rs)              3/20 ·    48s ·  3.2k tokens
//! ```
//!
//! Each number stands in a column as wide as its widest cell, and the
//! numbers are the last thing a narrow row gives up: the words are cut
//! first, then the model's column, then the word `tokens` goes, then the
//! request count, and the name last. The name, the model and the words start
//! in the same cell on every row ([`columns`]).
use crate::{
    layout::{self, Room},
    line::{Fill, Line, Tone},
    live::tokens,
    picker::{self, Item},
    scene::{AgentRow, Scene},
    working::lasted,
};
pub(crate) use columns::Painted;
use columns::{Columns, GAP, PART};
use writfold_harness::{id::AgentId, turn::Ended};

/// The most agent rows shown; more active agents share one summary row,
/// so a crowd never pushes the prompt off the screen.
pub const AGENT_ROWS: usize = 4;

/// A row before its numbers have a column.
struct Row {
    /// The lane, the glyph and the name; the count line's words.
    left: Line,
    /// The model, when it is not the main agent's.
    model: Option<model::Named>,
    /// The count line has no columns of its own.
    spans: bool,
    /// `✉ 2`, while mail waits.
    flag: String,
    words: String,
    tone: Tone,
    /// The request count, the time and the tokens, each when known.
    numbers: [Option<String>; 3],
    focused: bool,
}

fn cells(text: &str, room: Room) -> usize {
    text.chars().map(room.measure).sum()
}

fn spaces(count: usize) -> String {
    " ".repeat(count)
}

/// `12.4k`, of `12.4k tokens`.
fn bare(text: &str) -> &str {
    text.strip_suffix(" tokens").unwrap_or(text)
}

/// An agent's time and tokens, each when it is known: a child's since it
/// was spawned, the root's since its turn began.
pub(crate) fn spent(scene: &Scene, row: &AgentRow) -> (Option<String>, Option<String>) {
    let used = match row.parent {
        Some(_) => row.tokens,
        None => (row.tokens)
            .map(|count| count.saturating_sub(row.before))
            .filter(|count| *count > 0),
    };
    (scene.time_of(row).map(lasted), used.map(tokens))
}

/// The lane, the glyph by state and the name.
fn left(row: &AgentRow, depth: usize, focused: bool) -> Line {
    let mut line = Line::new(Tone::Accent, if focused { "❯ " } else { "  " });
    line.push(Tone::Plain, &"  ".repeat(depth));
    let (glyph, tone) = match (row.parent, row.active, row.ended) {
        (None, _, _) => ("● ", Tone::Good),
        (Some(_), true, _) | (Some(_), false, None) => ("○ ", Tone::Faint),
        (Some(_), false, Some(Ended::Settled)) => ("✓ ", Tone::Good),
        (Some(_), false, Some(_)) => ("✗ ", Tone::Bad),
    };
    line.push(tone, glyph);
    let name = match (row.parent, row.active, row.ended) {
        (None, _, _) => Tone::Strong,
        (Some(_), false, Some(_)) => Tone::Dim,
        (Some(_), _, _) => Tone::Amber,
    };
    line.push(name, &row.name);
    line
}

fn laid(scene: &Scene, row: &AgentRow, (depth, focused): (usize, bool)) -> Row {
    let (words, tone) = match scene.waiting_place(row.agent) {
        Some(place) => (waiting(place), Tone::Amber),
        None => (row.status.clone(), Tone::Dim),
    };
    let (time, used) = spent(scene, row);
    let requests = (row.spent.granted).map(|granted| format!("{}/{granted}", row.spent.requests));
    Row {
        left: left(row, depth, focused),
        model: model::Named::of(scene, row.agent),
        spans: false,
        flag: match row.mail {
            0 => String::new(),
            mail => format!("✉ {mail}"),
        },
        words,
        tone,
        numbers: [requests, time, used],
        focused,
    }
}

impl Columns {
    /// The numbers of one row, each right-aligned in its column.
    fn push(&self, line: &mut Line, numbers: &[Option<String>; 3], room: Room) {
        let mut before = false;
        let mut first = true;
        for (width, number) in self.widths.iter().zip(numbers) {
            if *width == 0 {
                continue;
            }
            let text = number
                .as_deref()
                .map_or("", |text| if self.word { text } else { bare(text) });
            if !first {
                if before && !text.is_empty() {
                    line.push(Tone::Faint, PART);
                } else {
                    line.push(Tone::Plain, &spaces(cells(PART, room)));
                }
            }
            line.push(
                Tone::Plain,
                &spaces(width.saturating_sub(cells(text, room))),
            );
            line.push(Tone::Dim, text);
            before |= !text.is_empty();
            first = false;
        }
    }
}

/// A row up to its flag and words: the name, cut to its column, and the
/// model in its own, never past `kept` cells.
fn placed(row: &Row, columns: &Columns, kept: usize, room: Room) -> Line {
    let within = |width: usize| Room { width, ..room };
    let pad = |line: &mut Line, to: usize| {
        let used = cells(&line.text, room);
        line.push(Tone::Plain, &spaces(to.saturating_sub(used)));
    };
    let name = columns.name.saturating_sub(1).min(kept);
    let mut line = layout::fit_line(row.left.clone(), within(name));
    pad(&mut line, columns.name.min(kept));
    if columns.model > 0 {
        let cell = columns.model.min(kept.saturating_sub(columns.name));
        if cell > 0 {
            line.push(
                Tone::Dim,
                &layout::fit(&columns.cell(row, room), within(cell)),
            );
        }
        pad(&mut line, columns.words().min(kept));
    }
    line
}

/// One row: its name, its mail and its words, then its numbers at the
/// right edge.
fn drawn(row: Row, columns: &Columns, room: Room) -> Line {
    let right = columns.right(room);
    let within = |width: usize| Room { width, ..room };
    let kept = (room.width)
        .saturating_sub(right)
        .saturating_sub(if right > 0 { GAP } else { 0 })
        .saturating_sub(cells(&row.flag, room));
    let words = columns.room_for(&row, room);
    let mut line = match row.spans {
        true => layout::fit_line(row.left, within(kept)),
        false => placed(&row, columns, kept, room),
    };
    line.push(Tone::Accent, &row.flag);
    if words > 0 && !row.words.is_empty() {
        if !row.flag.is_empty() {
            line.push(Tone::Faint, PART);
        }
        line.push(row.tone, &layout::fit(&row.words, within(words)));
    }
    if right > 0 {
        let gap = (room.width)
            .saturating_sub(cells(&line.text, room))
            .saturating_sub(right);
        line.push(Tone::Plain, &spaces(gap));
        columns.push(&mut line, &row.numbers, room);
        // A cell at the end that is not known leaves nothing.
        line.truncate(line.text.trim_end().len());
    }
    let line = layout::fit_line(line, room);
    if row.focused {
        line.filled(Fill::Focus)
    } else {
        line
    }
}

/// What an agent's row says while its request waits for the operator: the
/// request shown, or its place in line (`2nd`).
pub(crate) fn waiting(place: usize) -> String {
    if place == 0 {
        return "waiting for the operator".to_owned();
    }
    let number = place.saturating_add(1);
    let suffix = match number {
        2 => "nd",
        3 => "rd",
        _ => "th",
    };
    format!("asked · {number}{suffix} in line")
}

/// The agent rows, shown below the status line while a child agent is at
/// work or waiting for its parent's turn to end: the agents in tree order,
/// the focused one marked. Past [`AGENT_ROWS`] rows a window follows the
/// focus and a count line says what is folded.
pub fn agent_rows(scene: &Scene, room: Room, focus: Option<Item>) -> Vec<Line> {
    agent_rows_with(scene, room, focus).0
}

/// [`agent_rows`], and what each row is of (none for a count line or a
/// note): what a press on a row means. The background tasks follow the
/// agents.
pub fn agent_rows_with(
    scene: &Scene,
    room: Room,
    focus: Option<Item>,
) -> (Vec<Line>, Vec<Option<Item>>) {
    let (mut out, mut hits) = agents_part(scene, room, focus.and_then(Item::agent));
    let (lines, tasks) = tasks::rows(scene, room, focus);
    out.extend(lines);
    hits.extend(tasks);
    (out, hits)
}

fn agents_part(
    scene: &Scene,
    room: Room,
    focus: Option<AgentId>,
) -> (Vec<Line>, Vec<Option<Item>>) {
    let roster = picker::agents(scene);
    let window = if roster.len() > AGENT_ROWS.saturating_add(1) {
        AGENT_ROWS
    } else {
        roster.len()
    };
    let at = focus
        .and_then(|focus| roster.iter().position(|(agent, _)| *agent == focus))
        .unwrap_or(0);
    let first = at
        .saturating_add(1)
        .saturating_sub(window)
        .min(roster.len().saturating_sub(window));
    let find = |agent: AgentId| scene.agents.iter().find(|row| row.agent == agent);
    let (mut every, mut hits, mut folded) = (Vec::new(), Vec::new(), Vec::new());
    let mut shown = 0..0;
    for (place, (agent, depth)) in roster.iter().enumerate() {
        let Some(row) = find(*agent) else {
            continue;
        };
        every.push(laid(scene, row, (*depth, focus == Some(*agent))));
        if place >= first && place < first.saturating_add(window) {
            let at = every.len();
            shown = match shown.is_empty() {
                true => at.saturating_sub(1)..at,
                false => shown.start..at,
            };
            hits.push(Some(Item::Agent(*agent)));
        } else {
            folded.push(row);
        }
    }
    let more = (!folded.is_empty()).then(|| Folded::of(scene, &folded));
    let sum = more.as_ref().and_then(|more| more.tokens.as_deref());
    // Every agent is measured, the folded ones too: nothing moves as the
    // focus scrolls.
    let mut held = scene.held.get();
    let columns = Columns::fitted(&every, sum, &mut held, room);
    scene.held.set(held);
    let mut out: Vec<Line> = (every.into_iter())
        .skip(shown.start)
        .take(shown.len())
        .map(|row| drawn(row, &columns, room))
        .collect();
    if let Some(more) = more {
        out.push(more.line(&columns, room));
        hits.push(None);
    }
    (out, hits)
}

/// The agents past the rows shown.
struct Folded {
    count: usize,
    working: usize,
    tokens: Option<String>,
}

impl Folded {
    fn of(scene: &Scene, rows: &[&AgentRow]) -> Self {
        let root = |row: &&&AgentRow| row.parent.is_none();
        // The root's tokens are this turn's, as on its own row.
        let used = (rows.iter()).map(|row| match row.parent {
            Some(_) => row.tokens.unwrap_or(0),
            None => (row.tokens.unwrap_or(0)).saturating_sub(row.before),
        });
        let sum = used.fold(0, u64::saturating_add);
        Folded {
            count: rows.len(),
            working: (rows.iter())
                .filter(|row| row.active || root(row) && scene.working(row.agent))
                .count(),
            tokens: (sum > 0).then(|| tokens(sum)),
        }
    }

    fn line(&self, columns: &Columns, room: Room) -> Line {
        let mut words = format!("    + {} more agents", self.count);
        if self.working > 0 {
            words.push_str(&format!(" · {} at work", self.working));
        }
        words.push_str(" · ↓ moves through them");
        let row = Row {
            left: Line::new(Tone::Dim, words),
            model: None,
            spans: true,
            flag: String::new(),
            words: String::new(),
            tone: Tone::Dim,
            numbers: [None, None, self.tokens.clone()],
            focused: false,
        };
        drawn(row, columns, room)
    }
}

mod columns;
pub(crate) mod model;
pub(crate) mod tasks;
#[cfg(test)]
mod tests;
