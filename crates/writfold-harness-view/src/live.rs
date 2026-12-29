//! Splitting the scene into what is committed and what is still live.
use crate::cells::Room;
use crate::{
    cache::LineCache,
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
    /// Cached open main blocks after `committed`: `(block_index, row_count)` (#1800).
    open: Vec<(usize, usize)>,
    /// Total rows across `open`.
    open_len: usize,
}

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
            settled &= !block.open && !block.colour.pending();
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
        crate::cells::assert_frame(&frame.commit, room, &crate::cells::Declared::default());
        crate::cells::assert_frame(&frame.live, room, &crate::cells::Declared::default());
        frame
    }

    /// Full-screen frame preparation (#1800): commits closed main blocks and
    /// ensures open blocks are laid in `cache` without cloning open rows.
    /// Returns `(commit, open_row_count)`; callers read visible rows via
    /// [`Composer::open_row`].
    pub fn prepare_open(&mut self, scene: &Scene, room: Room) -> (Vec<Line>, usize) {
        let mut commit = Vec::new();
        let mut settled = true;
        let main = scene
            .blocks
            .iter()
            .enumerate()
            .filter(|(_, block)| block.agent == AgentId::MAIN)
            .skip(self.committed);
        let mut newly = 0_usize;
        self.open.clear();
        self.open_len = 0;
        for (index, block) in main {
            settled &= !block.open && !block.colour.pending();
            let laid = self.cache.rows(index, block, room);
            if settled {
                commit.extend_from_slice(laid);
                commit.push(Line::new(Tone::Plain, ""));
                self.cache.forget(index);
                newly = newly.saturating_add(1);
            } else {
                let len = laid.len();
                self.open.push((index, len));
                self.open_len = self.open_len.saturating_add(len);
            }
        }
        self.committed = self.committed.saturating_add(newly);
        crate::cells::assert_frame(&commit, room, &crate::cells::Declared::default());
        (commit, self.open_len)
    }

    /// Zero-clone indexed lookup into the open blocks prepared by
    /// [`Composer::prepare_open`] (#1800).
    pub fn open_row(&self, mut index: usize) -> Option<&Line> {
        for &(block, len) in &self.open {
            if index < len {
                return self.cache.cached_row(block, index);
            }
            index = index.saturating_sub(len);
        }
        None
    }
}

#[cfg(test)]
mod tests;
