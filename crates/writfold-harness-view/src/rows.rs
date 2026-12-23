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
//! first, then the word `tokens` goes, then the request count, then the
//! words, and the name last.
use crate::{
    layout::{self, Room},
    line::{Fill, Line, Tone},
    live::tokens,
    picker,
    scene::{AgentRow, Scene},
    working::lasted,
};
use writfold_harness::{id::AgentId, turn::Ended};

/// The most agent rows shown; more active agents share one summary row,
/// so a crowd never pushes the prompt off the screen.
pub const AGENT_ROWS: usize = 4;
/// Where the words of a row start.
const WORDS: usize = 18;
/// The cells between a row's words and its numbers, at least.
const GAP: usize = 2;
/// The words a row keeps before the word `tokens` goes.
const LEGIBLE: usize = 10;
/// From this width the request count is always whole.
const COUNTED: usize = 48;
/// The least of a name that is worth a number's place.
const NAMED: usize = 6;
const PART: &str = " · ";

/// A row before its numbers have a column.
struct Row {
    /// The lane, the glyph and the name, up to the words.
    left: Line,
    /// `✉ 2`, while mail waits.
    flag: String,
    words: String,
    tone: Tone,
    /// The request count, the time and the tokens, each when known.
    numbers: [Option<String>; 3],
    focused: bool,
}

/// Which numbers are shown, and how wide each column is.
#[derive(Clone, Copy)]
struct Columns {
    widths: [usize; 3],
    /// The tokens are followed by their word.
    word: bool,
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

/// The lane, the glyph by state and the name, padded to the words.
fn left((row, model): (&AgentRow, Option<&str>), depth: usize, focused: bool, room: Room) -> Line {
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
    if let Some(model) = model {
        line.push(Tone::Plain, "  ");
        line.push(Tone::Dim, model);
    }
    let used = cells(&line.text, room);
    line.push(Tone::Plain, &spaces(WORDS.saturating_sub(used).max(1)));
    line
}

fn laid(
    scene: &Scene,
    row: &AgentRow,
    (depth, focused, tagged): (usize, bool, bool),
    room: Room,
) -> Row {
    let (words, tone) = match scene.waiting_place(row.agent) {
        Some(place) => (waiting(place), Tone::Amber),
        None => (row.status.clone(), Tone::Dim),
    };
    let (time, used) = spent(scene, row);
    let requests = (row.spent.granted).map(|granted| format!("{}/{granted}", row.spent.requests));
    Row {
        left: {
            let model = scene.other_model(row.agent).filter(|_| tagged);
            left((row, model.as_deref()), depth, focused, room)
        },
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
    /// Every column the rows need; the folded agents' tokens count too.
    fn all(rows: &[Row], folded: Option<&str>, room: Room) -> Self {
        let widest = |at: usize| {
            (rows
                .iter()
                .filter_map(|row| row.numbers.get(at)?.as_deref()))
            .chain(folded.filter(|_| at == 2))
            .map(|text| cells(text, room))
            .max()
            .unwrap_or(0)
        };
        Columns {
            widths: [widest(0), widest(1), widest(2)],
            word: true,
        }
    }

    fn wordless(mut self, room: Room) -> Self {
        let [_, _, used] = &mut self.widths;
        *used = used.saturating_sub(cells(" tokens", room));
        self.word = false;
        self
    }

    fn without(mut self, at: usize) -> Self {
        if let Some(width) = self.widths.get_mut(at) {
            *width = 0;
        }
        self
    }

    /// The cells of the whole right side.
    fn width(&self, room: Room) -> usize {
        let shown = self.widths.iter().filter(|width| **width > 0).count();
        (self.widths.iter().sum::<usize>())
            .saturating_add(shown.saturating_sub(1).saturating_mul(cells(PART, room)))
    }

    /// The cells left for a row's words.
    fn room_for(&self, row: &Row, room: Room) -> usize {
        let flag = match (row.flag.is_empty(), row.words.is_empty()) {
            (true, _) => 0,
            (false, true) => cells(&row.flag, room),
            (false, false) => cells(&row.flag, room).saturating_add(cells(PART, room)),
        };
        (room.width)
            .saturating_sub(cells(&row.left.text, room))
            .saturating_sub(flag)
            .saturating_sub(self.width(room))
            .saturating_sub(GAP)
    }

    /// Whether every row's words can still be read.
    fn legible(&self, rows: &[Row], room: Room) -> bool {
        (rows.iter()).all(|row| self.room_for(row, room) >= LEGIBLE.min(cells(&row.words, room)))
    }

    /// Whether every row's name keeps its first letters.
    fn named(&self, rows: &[Row], room: Room) -> bool {
        rows.iter().all(|row| {
            let taken = self.width(room).saturating_add(cells(&row.flag, room));
            room.width.saturating_sub(taken) >= NAMED.saturating_add(GAP)
        })
    }

    /// What the rows can show at this width: the same for every row.
    fn fitted(rows: &[Row], folded: Option<&str>, room: Room) -> Self {
        let all = Columns::all(rows, folded, room);
        if all.legible(rows, room) {
            return all;
        }
        let mut now = all.wordless(room);
        if room.width < COUNTED && !now.legible(rows, room) {
            now = now.without(0);
        }
        for at in 0..3 {
            if !now.named(rows, room) {
                now = now.without(at);
            }
        }
        now
    }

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

/// One row: its name, its mail and its words, then its numbers at the
/// right edge.
fn drawn(row: Row, columns: &Columns, room: Room) -> Line {
    let right = columns.width(room);
    let within = |width: usize| Room { width, ..room };
    let kept = (room.width)
        .saturating_sub(right)
        .saturating_sub(if right > 0 { GAP } else { 0 })
        .saturating_sub(cells(&row.flag, room));
    let words = columns.room_for(&row, room);
    let mut line = layout::fit_line(row.left, within(kept));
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
pub fn agent_rows(scene: &Scene, room: Room, focus: Option<AgentId>) -> Vec<Line> {
    agent_rows_with(scene, room, focus).0
}

/// The rows with their numbers' columns. A child's model is named where it
/// takes no number's place and leaves the words readable (#976).
fn fitted_rows(
    scene: &Scene,
    shown: &[(&AgentRow, usize, bool)],
    sum: Option<&str>,
    room: Room,
) -> (Vec<Row>, Columns) {
    let build = |tagged: bool| -> (Vec<Row>, Columns) {
        let rows: Vec<Row> = (shown.iter())
            .map(|(row, depth, focused)| laid(scene, row, (*depth, *focused, tagged), room))
            .collect();
        let columns = Columns::fitted(&rows, sum, room);
        (rows, columns)
    };
    let (plain, named) = (build(false), build(true));
    let whole = named.1.widths == plain.1.widths && named.1.word == plain.1.word;
    if whole && named.1.legible(&named.0, room) {
        named
    } else {
        plain
    }
}

/// [`agent_rows`], and which agent each row is (none for the count line):
/// what a press on a row means.
pub fn agent_rows_with(
    scene: &Scene,
    room: Room,
    focus: Option<AgentId>,
) -> (Vec<Line>, Vec<Option<AgentId>>) {
    let roster = picker::roster(scene);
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
    let (mut shown, mut hits, mut folded) = (Vec::new(), Vec::new(), Vec::new());
    for (place, (agent, depth)) in roster.iter().enumerate() {
        let Some(row) = find(*agent) else {
            continue;
        };
        if place >= first && place < first.saturating_add(window) {
            shown.push((row, *depth, focus == Some(*agent)));
            hits.push(Some(*agent));
        } else {
            folded.push(row);
        }
    }
    let more = (!folded.is_empty()).then(|| Folded::of(scene, &folded));
    let sum = more.as_ref().and_then(|more| more.tokens.as_deref());
    let (rows, columns) = fitted_rows(scene, &shown, sum, room);
    let mut out: Vec<Line> = (rows.into_iter())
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
            flag: String::new(),
            words: String::new(),
            tone: Tone::Dim,
            numbers: [None, None, self.tokens.clone()],
            focused: false,
        };
        drawn(row, columns, room)
    }
}

#[cfg(test)]
mod tests;
