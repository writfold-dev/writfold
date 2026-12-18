//! Splitting the scene into what is committed and what is still live.
use crate::{
    cache::LineCache,
    layout::{self, Room},
    line::{Line, Tone},
    scene::Scene,
};
use writfold_harness::id::AgentId;

/// One frame's worth of rows.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Frame {
    /// Rows to append to the scrollback, once. Never repainted.
    pub commit: Vec<Line>,
    /// The whole live region, top to bottom.
    pub live: Vec<Line>,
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
/// so a crowd never pushes the main agent's work off the live region.
pub const AGENT_ROWS: usize = 4;

fn agent_rows(scene: &Scene, room: Room, out: &mut Vec<Line>) {
    let active: Vec<_> = scene.agents.iter().filter(|row| row.active).collect();
    let shown = if active.len() > AGENT_ROWS.saturating_add(1) {
        AGENT_ROWS
    } else {
        active.len()
    };
    for row in active.iter().take(shown) {
        let mark = if row.parent.is_some() { "  ○" } else { "●" };
        let text = format!("{mark} {:<10} {}", row.name, row.status);
        out.push(Line::new(Tone::Dim, layout::fit(&text, room)));
    }
    let more = active.len().saturating_sub(shown);
    if more > 0 {
        let text = format!("  + {more} more agents working · ctrl+o shows their output");
        out.push(Line::new(Tone::Dim, layout::fit(&text, room)));
    }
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
        agent_rows(scene, room, &mut live);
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
