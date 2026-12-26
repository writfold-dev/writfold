//! The decision box in the live session (#551, #966): when it has the
//! keys, what it paints, and the bell when one opens.
use super::{Present, Size, Step};
use crate::{
    edge::{Input, at::Said},
    inline::Inline,
};
use std::io::{self, Write};
use writfold_harness_view::{
    clock::Cause,
    decide::{self, Tab},
    layout::Room,
    scene::Scene,
};

/// The longest that keys dropped under a box keep it from taking any: a key
/// held down does not lock it for ever.
const HUSH_CAP_MS: u64 = 5_000;

/// How long without a key makes a terminal idle for the bell.
const IDLE_MS: u64 = 5_000;

/// What the live session knows of the decision box.
#[derive(Default)]
pub(super) struct Asking {
    /// The box of the requests that wait.
    pub boxed: Option<decide::Box>,
    /// The tab that was on the last frame.
    drawn: Option<Tab>,
    /// Where a press names a row: (line of the box, row of its tab).
    pub hits: Vec<(usize, usize)>,
    /// The live region's row where the box begins.
    pub top: usize,
    /// When the operator last pressed a key, in loop milliseconds.
    pub last_input: u64,
    /// A key went to the prompt since the last frame, and when one did.
    pub typing: bool,
    typed: Option<u64>,
    /// Since when a box that is shown has had its keys dropped.
    hushed_since: Option<u64>,
    /// The loop's clock at the last paint.
    pub now: u64,
}

impl Asking {
    /// Whether no input came for `ms`.
    pub fn idle(&self, ms: u64) -> bool {
        self.now.saturating_sub(self.last_input) >= ms
    }
}

impl Present {
    /// A box that opens over a draft takes no default from Enter. A command
    /// line is no draft: it opened the box, and leaves the prompt after it.
    pub(super) fn typed_before(&mut self) {
        if !self.surface.draft_empty() && !self.surface.typed().starts_with('/') {
            self.stray();
        }
    }

    /// Text that went to the prompt, typed or pasted, or a paste it refused:
    /// whichever box stands takes no default from the next Enter (#1608).
    pub(super) fn meant_for_the_prompt(&mut self, input: &Input) {
        let text = match input {
            Input::Draft { text, .. } => !text.is_empty(),
            Input::File(Said::TooLong(_) | Said::NotText) => true,
            _ => false,
        };
        if text {
            self.stray();
        }
    }

    fn stray(&mut self) {
        if let Some(open) = self.open_box.as_mut() {
            open.stray();
        }
        if let Some(offer) = self.offer.as_mut() {
            offer.stray();
        }
        if let Some(review) = self.review.as_mut() {
            review.stray();
        }
        if let Some(boxed) = self.ask.boxed.as_mut() {
            boxed.stray();
        }
    }

    /// A key for whichever box is in front.
    pub(super) fn box_key(&mut self, key: decide::Key, scene: &Scene) -> Step {
        if self.opening(scene) {
            return self.open_box_key(&key);
        }
        if self.offering(scene) {
            return self.offer_key(&key);
        }
        if self.reviewing(scene) {
            return self.review_key(&key);
        }
        self.decide_key(key, scene)
    }

    /// A key for the box: moving and typing answer nothing.
    pub(super) fn decide_key(&mut self, key: decide::Key, scene: &Scene) -> Step {
        let Some(boxed) = self.ask.boxed.as_mut() else {
            return Step::Continue;
        };
        let replies = boxed.key(key, &scene.asks);
        // With everything answered the keys are the prompt's again.
        let done = boxed.drafts.iter().all(|draft| draft.sent());
        let keys = boxed.armed() && !done;
        self.shared.set_box(keys, boxed.typing(&scene.asks));
        if replies.is_empty() {
            Step::Continue
        } else {
            Step::Answer(replies)
        }
    }

    /// Whether a key has gone elsewhere since the last frame: into the
    /// prompt, or dropped because it was typed for a screen that gave way
    /// (#1120). Either way the box waits for a quiet time (#970), and for
    /// dropped keys no longer than [`HUSH_CAP_MS`] after it was shown.
    fn typed_for_the_box(&mut self) -> bool {
        let shown = self.ask.drawn.is_some() && self.shared.hush_stage() == 1;
        let now = self.ask.now;
        self.ask.hushed_since = shown.then(|| self.ask.hushed_since.unwrap_or(now));
        let since = self.ask.hushed_since;
        let capped = since.is_some_and(|at| now >= at.saturating_add(HUSH_CAP_MS));
        let dropped = self.shared.take_hushed() && !capped;
        std::mem::take(&mut self.ask.typing) | dropped
    }

    /// Follow the requests that wait: the box, its keys, its rows. The rows
    /// it takes in the live region, none when no request waits.
    pub(super) fn decide<W: Write>(
        &mut self,
        scene: &Scene,
        room: Room,
        size: Size,
        screen: &mut Inline<W>,
    ) -> io::Result<usize> {
        if self.typed_for_the_box() {
            self.ask.typed = Some(self.ask.now);
        }
        let Some(front) = scene.front() else {
            self.shared.unhush();
            self.ask.boxed = None;
            self.ask.drawn = None;
            self.ask.hits.clear();
            self.surface.set_box(None);
            self.shared.set_box(false, false);
            // The box of open, the first start's, then a report's.
            let open = self.paint_open_box(room);
            if open > 0 {
                return Ok(open);
            }
            let offered = self.paint_offer(room, size);
            return Ok(if offered > 0 {
                offered
            } else {
                self.paint_review(room, size)
            });
        };
        if self.ask.boxed.is_none() {
            self.ring(scene, front, screen)?;
        }
        let held = !self.surface.draft_empty();
        let typed = self.ask.typed;
        let boxed = self.ask.boxed.get_or_insert_with(|| {
            let mut boxed = decide::Box::new(&scene.asks, held);
            if let Some(at) = typed {
                boxed.typed_into_prompt(at);
            }
            boxed
        });
        // A draft edited before the box takes keys still counts as it is.
        if !boxed.armed() {
            boxed.held = held;
        }
        boxed.sync(&scene.asks);
        if let Some(at) = typed {
            boxed.typed_into_prompt(at);
        }
        boxed.height = Some(size.height);
        boxed.bare = screen.theme().colourless();
        boxed.laid(&scene.asks, room);
        boxed.tick(self.ask.now, self.ask.drawn == Some(boxed.open));
        let done = boxed.drafts.iter().all(|draft| draft.sent());
        let keys = boxed.armed() && !done;
        self.shared.set_box(keys, boxed.typing(&scene.asks));
        self.shared.set_long(boxed.long());
        if keys {
            self.shared.unhush();
        }
        let name = |agent| scene.name(agent);
        let painted = boxed.paint(&scene.asks, &name, room);
        self.ask.drawn = Some(boxed.open);
        self.ask.hits = painted.hits;
        let rows = painted.lines.len();
        self.surface.set_box(Some(painted.lines));
        Ok(rows)
    }

    /// A box takes keys a while after its frame, so it is drawn again
    /// until it does. Marked once the frame is painted: with no turn
    /// running nothing else asks for one (#956).
    pub(super) fn draw_again(&mut self) {
        if self.ask.boxed.as_ref().is_some_and(|boxed| !boxed.live()) {
            self.clock.mark(Cause::Stream);
        }
    }

    /// The bell and the terminal's title when a box opens on a terminal
    /// the operator has not touched for a while (`WRITFOLD_BELL=0` turns
    /// it off).
    fn ring<W: Write>(
        &mut self,
        scene: &Scene,
        ask: &writfold_harness_view::scene::AskRow,
        screen: &mut Inline<W>,
    ) -> io::Result<()> {
        let idle = self.ask.idle(IDLE_MS);
        if !idle || std::env::var_os("WRITFOLD_BELL").is_some_and(|v| v == "0") {
            return Ok(());
        }
        let who = writfold_harness_view::decide::escape(&scene.name(ask.agent));
        screen.raw(&format!("\x07\x1b]0;writfold: {who} asks\x07"))
    }

    /// A press on one of the box's rows: it focuses, and a second press
    /// confirms. None when the press is not on one.
    pub(super) fn click_choice<W: Write>(
        &mut self,
        row: u16,
        screen: &Inline<W>,
        scene: &Scene,
    ) -> Option<Step> {
        let line = screen
            .region_row(usize::from(row))?
            .checked_sub(self.ask.top)?;
        let hit = self.ask.hits.iter().find(|hit| hit.0 == line);
        let at = hit.map(|hit| hit.1).filter(|_| self.pager.is_none())?;
        Some(self.decide_key(decide::Key::Click(at), scene))
    }
}
