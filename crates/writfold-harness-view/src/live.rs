//! Splitting the scene into what is committed and what is still live.
use crate::{
    cache::LineCache,
    layout::Room,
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
}

/// Turns scenes into frames, remembering what was already committed.
#[derive(Debug, Default)]
pub struct Composer {
    pub cache: LineCache,
    /// How many of the main agent's blocks are in the scrollback.
    committed: usize,
}

fn agent_rows(scene: &Scene, out: &mut Vec<Line>) {
    for row in scene.agents.iter().filter(|row| row.active) {
        let mark = if row.parent.is_some() { "  ○" } else { "●" };
        out.push(Line::new(
            Tone::Dim,
            format!("{mark} {:<10} {}", row.name, row.status),
        ));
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
        for (index, block) in main {
            settled &= !block.open;
            let laid = self.cache.rows(index, block, room);
            if settled {
                frame.commit.extend_from_slice(laid);
                frame.commit.push(Line::new(Tone::Plain, ""));
                self.cache.forget(index);
                newly = newly.saturating_add(1);
            } else {
                live.extend_from_slice(laid);
            }
        }
        self.committed = self.committed.saturating_add(newly);
        agent_rows(scene, &mut live);
        let hidden = live.len().saturating_sub(rows.max(1));
        if hidden > 0 {
            let note = Line::new(
                Tone::Dim,
                format!("… {} rows above", hidden.saturating_add(1)),
            );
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
