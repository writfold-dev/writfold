//! How long the loop may sleep (#1793): the one function that names every
//! time at which a frame would differ with no event. What a thread finds is
//! no such time: it wakes the loop ([`crate::wake`]).
use super::{PAGER_MS, Present, Size};
use crate::inline::Inline;
use std::{
    io::{self, Write},
    time::Duration,
};
use writfold_harness_view::scene::Scene;

/// `left` from `now_ms` on, by the loop's clock; never short of it.
pub fn after(now_ms: u64, left: Duration) -> u64 {
    let left = left.as_micros().div_ceil(1_000);
    now_ms.saturating_add(u64::try_from(left).unwrap_or(u64::MAX))
}

fn logged(now_ms: u64) {
    use std::io::Write as _;
    let Some(log) = std::env::var_os("WRITFOLD_LATE_LOG") else {
        return;
    };
    let mut open = std::fs::OpenOptions::new();
    let file = open.create(true).append(true).open(log);
    // The check is the script's: a log that cannot be written is its loss.
    if let Ok(mut file) = file
        && writeln!(file, "a frame at {now_ms} ms").is_err()
    {}
}

impl Present {
    /// [`Present::paint`], and the count of the frames that came late.
    /// Returns whether a frame was painted.
    pub fn paint_counted<W: Write>(
        &mut self,
        now_ms: u64,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<bool> {
        let painted = self.paint(now_ms, screen, scene, size)?.is_some();
        if painted {
            self.count_forgotten(now_ms);
        }
        Ok(painted)
    }

    /// Count a frame that only the longest sleep's end brought: its source
    /// did not wake the loop, or its deadline is not in [`Present::due`]. In
    /// a debug build with `WRITFOLD_LATE_LOG` set it is written to that file
    /// too, and every terminal script fails on one.
    fn count_forgotten(&mut self, now_ms: u64) {
        if !std::mem::take(&mut self.slow) {
            return;
        }
        self.forgotten = self.forgotten.saturating_add(1);
        if cfg!(debug_assertions) {
            logged(now_ms);
        }
    }

    /// The nearest of those times, by the loop's clock. None: nothing
    /// changes until something comes.
    pub fn due(&self, now_ms: u64, scene: &Scene) -> Option<u64> {
        let frame = self.clock.sleep_ms(now_ms);
        let beat = (self.turn.as_ref())
            .filter(|_| scene.front().is_none())
            .map(|turn| turn.next_beat(now_ms));
        let page = (self.paged_at)
            .filter(|_| self.stale && self.pager.is_some())
            .map(|at| at.saturating_add(PAGER_MS));
        let read = self.watch.as_ref().and_then(super::plan::Watch::due);
        let typing = self
            .presence
            .typing_grace_due(now_ms, self.composing(scene));
        let times = [
            frame.map(|left| now_ms.saturating_add(left)),
            beat,
            scene.next_second(),
            page,
            self.sent.next(),
            self.ask.ripe,
            self.owner.due(),
            self.pick_wait_until,
            self.said_for().map(|left| after(now_ms, left)),
            read.map(|left| after(now_ms, left)),
            typing,
        ];
        times.into_iter().flatten().min()
    }
}

#[cfg(test)]
mod tests;
