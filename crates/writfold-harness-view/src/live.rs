//! Splitting the scene into what is committed and what is still live.
use crate::{
    cache::LineCache,
    layout::{self, Room},
    line::{Fill, Line, Tone},
    picker,
    scene::{AgentRow, Scene},
};
use writfold_harness::{id::AgentId, turn::Ended};

/// One frame's worth of rows.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Frame {
    /// Rows to append to the scrollback, once. Never repainted.
    pub commit: Vec<Line>,
    /// The whole live region, top to bottom.
    pub live: Vec<Line>,
    /// How many of the live region's last rows are the prompt and what is
    /// under it: on the full screen they do not scroll.
    pub fixed: usize,
    /// Where the terminal's cursor rests after the frame: a row of the
    /// live region and a column in cells. `None` hides it.
    pub cursor: Option<(usize, usize)>,
}

/// Turns scenes into frames, remembering what was already committed.
#[derive(Debug, Default)]
pub struct Composer {
    pub cache: LineCache,
    /// How many of the main agent's blocks are in the scrollback.
    committed: usize,
}

/// The most agent rows shown; more active agents share one summary row,
/// so a crowd never pushes the prompt off the screen.
pub const AGENT_ROWS: usize = 4;

/// `12.4k tokens`, `980 tokens`, `1.2M tokens`.
pub(crate) fn tokens(count: u64) -> String {
    let tenths = |unit: u64| {
        // `unit` is a nonzero constant below; a zero would read as 0.0.
        let whole = count.checked_div(unit).unwrap_or(0);
        let tenth = count
            .checked_rem(unit)
            .and_then(|part| part.checked_div(unit.checked_div(10)?))
            .unwrap_or(0);
        format!("{whole}.{tenth}")
    };
    match count {
        0..=999 => format!("{count} tokens"),
        1_000..=999_999 => format!("{}k tokens", tenths(1_000)),
        _ => format!("{}M tokens", tenths(1_000_000)),
    }
}

/// One agent's row: the focus lane, a glyph by state, the name, what it
/// is doing and the tokens it has used.
fn agent_row(row: &AgentRow, depth: usize, focused: bool, room: Room) -> Line {
    let lane = if focused { "❯ " } else { "  " };
    let mut line = Line::new(Tone::Accent, lane);
    line.push(Tone::Plain, &"  ".repeat(depth));
    let (glyph, tone) = match (row.parent, row.active, row.ended) {
        (None, _, _) => ("● ", Tone::Good),
        (Some(_), true, _) | (Some(_), false, None) => ("○ ", Tone::Faint),
        (Some(_), false, Some(Ended::Settled)) => ("✓ ", Tone::Good),
        (Some(_), false, Some(_)) => ("✗ ", Tone::Bad),
    };
    line.push(tone, glyph);
    let name = if row.parent.is_none() {
        Tone::Strong
    } else {
        Tone::Amber
    };
    line.push(name, &row.name);
    // Statuses line up whatever the depth: column 18, or one past the name.
    let used = line.text.chars().count();
    line.push(
        Tone::Plain,
        &" ".repeat(18_usize.saturating_sub(used).max(1)),
    );
    // What the agent is doing gives way first: tokens, then the words. The
    // count of mail waiting stays whole at any width.
    let flag = (row.mail > 0).then(|| format!(" · ✉ {}", row.mail));
    let cells = |text: &str| text.chars().map(room.measure).sum::<usize>();
    let left = cells(&line.text).saturating_add(flag.as_deref().map_or(0, cells));
    let avail = room.width.saturating_sub(left);
    let with_tokens = row.tokens.map(|count| format!(" · {}", tokens(count)));
    let full = format!("{}{}", row.status, with_tokens.as_deref().unwrap_or(""));
    if cells(&full) <= avail {
        line.push(Tone::Dim, &row.status);
        if let Some(count) = row.tokens {
            line.push(Tone::Faint, " · ");
            line.push(Tone::Dim, &tokens(count));
        }
    } else {
        line.push(
            Tone::Dim,
            &layout::fit(
                &row.status,
                Room {
                    width: avail,
                    ..room
                },
            ),
        );
    }
    if let Some(flag) = &flag {
        line.push(Tone::Accent, flag);
    }
    let line = if focused {
        line.filled(Fill::Focus)
    } else {
        line
    };
    layout::fit_line(line, room)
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

/// [`agent_rows`], and which agent each row is (none for the count line):
/// what a press on a row means.
pub fn agent_rows_with(
    scene: &Scene,
    room: Room,
    focus: Option<AgentId>,
) -> (Vec<Line>, Vec<Option<AgentId>>) {
    let roster = picker::roster(scene);
    let mut out = Vec::new();
    let mut hits = Vec::new();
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
    for (agent, depth) in roster.iter().skip(first).take(window) {
        if let Some(row) = scene.agents.iter().find(|row| row.agent == *agent) {
            let mut row = row.clone();
            if let Some(place) = scene.waiting_place(*agent) {
                row.status = waiting(place);
            }
            let row = &row;
            out.push(agent_row(row, *depth, focus == Some(*agent), room));
            hits.push(Some(*agent));
        }
    }
    let more = roster.len().saturating_sub(window);
    if more > 0 {
        let text =
            format!("    + {more} more agents · ↓ moves through them · ctrl+o shows their output");
        out.push(Line::new(Tone::Dim, layout::fit(&text, room)));
        hits.push(None);
    }
    (out, hits)
}

impl Composer {
    /// The next frame. A block is committed once it and every block before
    /// it are closed; the rest is live, cut to its last `rows` rows.
    ///
    /// Only the main agent's blocks form the transcript. A child's work is
    /// its agent row here and its own transcript on request (#478).
    pub fn compose(&mut self, scene: &Scene, room: Room, rows: usize) -> Frame {
        let mut frame = Frame::default();
        let mut live = Vec::new();
        let mut settled = true;
        let main = scene
            .blocks
            .iter()
            .enumerate()
            .filter(|(_, block)| block.agent == AgentId::MAIN)
            .skip(self.committed);
        let mut newly = 0_usize;
        // Rows of open blocks never shown: a long answer keeps only the
        // rows that can reach the screen, so a frame's cost is the screen,
        // not the answer.
        let mut dropped = 0_usize;
        let keep = rows.max(1).saturating_add(1);
        for (index, block) in main {
            settled &= !block.open;
            let laid = self.cache.rows(index, block, room);
            if settled {
                frame.commit.extend_from_slice(laid);
                frame.commit.push(Line::new(Tone::Plain, ""));
                self.cache.forget(index);
                newly = newly.saturating_add(1);
            } else {
                let skip = laid.len().saturating_sub(keep);
                dropped = dropped.saturating_add(skip);
                live.extend_from_slice(laid.get(skip..).unwrap_or_default());
            }
        }
        self.committed = self.committed.saturating_add(newly);
        let hidden = live.len().saturating_sub(rows.max(1));
        if hidden > 0 || dropped > 0 {
            let above = hidden.saturating_add(1).saturating_add(dropped);
            let note = Line::new(Tone::Dim, format!("… {above} rows above"));
            frame.live.push(note);
            frame
                .live
                .extend(live.into_iter().skip(hidden.saturating_add(1)));
        } else {
            frame.live = live;
        }
        frame
    }
}

#[cfg(test)]
mod tests;
