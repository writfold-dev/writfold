//! The decision box in the live session (#551): which request has it, who
//! has the keys, what it paints, and the bell when one opens.
use super::{Present, Step};
use crate::inline::Inline;
use std::io::{self, Write};
use writfold_harness::id::RequestId;
use writfold_harness_view::{clock::Cause, decide, layout::Room, scene::Scene};

/// How long without a key makes a terminal idle for the bell.
const IDLE_MS: u64 = 5_000;

/// What the live session knows of the decision box.
#[derive(Default)]
pub(super) struct Asking {
    /// The box of the request in front.
    pub boxed: Option<decide::Box>,
    /// A frame with this box was painted.
    pub drawn: bool,
    /// The request the operator last answered: its box takes no more keys
    /// while the engine closes it.
    pub answered: Option<RequestId>,
    /// Where the first choice sits in the live region, and how many.
    pub choices: Option<(usize, usize)>,
    /// The live region's row where the box begins.
    pub top: usize,
    /// When the operator last pressed a key, in loop milliseconds.
    pub last_input: u64,
    /// The loop's clock at the last paint.
    pub now: u64,
}

impl Present {
    /// A key for the box: moving and typing answer nothing, a choice
    /// answers the request the box was opened on.
    pub(super) fn decide_key(&mut self, key: decide::Key, scene: &Scene) -> Step {
        let (Some(boxed), Some(ask)) = (self.ask.boxed.as_mut(), scene.front()) else {
            return Step::Continue;
        };
        if self.ask.answered == Some(ask.request) {
            return Step::Continue;
        }
        let reply = boxed.key(key, ask);
        self.shared.set_box(true, boxed.typing(ask));
        match reply {
            Some(reply) => {
                self.ask.answered = Some(reply.request);
                self.shared.set_box(false, false);
                Step::Answer(reply)
            }
            None => Step::Continue,
        }
    }

    /// Follow the request in front: its box, its keys, its rows. The rows
    /// the box takes in the live region, none when no request waits.
    pub(super) fn decide<W: Write>(
        &mut self,
        scene: &Scene,
        room: Room,
        screen: &mut Inline<W>,
    ) -> io::Result<usize> {
        let Some(ask) = scene.front() else {
            self.ask.boxed = None;
            self.ask.answered = None;
            self.ask.choices = None;
            self.surface.set_box(None);
            self.shared.set_box(false, false);
            return Ok(0);
        };
        if self.ask.boxed.as_ref().map(|b| b.request) != Some(ask.request) {
            self.ask.boxed = Some(decide::Box::new(ask.request, ask));
            self.ask.drawn = false;
            self.ask.answered = None;
            self.ring(scene, ask, screen)?;
        }
        let Some(boxed) = self.ask.boxed.as_mut() else {
            return Ok(0);
        };
        let total = decide::total_rows(ask, room);
        boxed.laid(total);
        boxed.tick(self.ask.now, self.ask.drawn);
        let keys = boxed.armed() && self.ask.answered != Some(ask.request);
        self.shared.set_box(keys, boxed.typing(ask));
        if !boxed.armed() {
            // A box takes keys 300 ms after its first frame: keep drawing.
            self.clock.mark(Cause::Stream);
        }
        let who = scene.name(ask.agent);
        let lines = boxed.lines(ask, &who, (1, scene.asks.len()), room);
        let count = decide::Box::rows_of(ask).len();
        self.ask.choices = Some((
            decide::Box::first_choice(total, decide::fact_rows(ask, room), ask.question.is_some()),
            count,
        ));
        self.ask.drawn = true;
        let rows = lines.len();
        self.surface.set_box(Some(lines));
        Ok(rows)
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
        let idle = self.ask.now.saturating_sub(self.ask.last_input) >= IDLE_MS;
        if !idle || std::env::var_os("WRITFOLD_BELL").is_some_and(|v| v == "0") {
            return Ok(());
        }
        let who = scene.name(ask.agent).replace(|c: char| c.is_control(), " ");
        screen.raw(&format!("\x07\x1b]0;writfold: {who} asks\x07"))
    }

    /// A press on one of the box's choice rows: it focuses, and a second
    /// press confirms. None when the press is not on one.
    pub(super) fn click_choice<W: Write>(
        &mut self,
        row: u16,
        screen: &Inline<W>,
        scene: &Scene,
    ) -> Option<Step> {
        let (first, count) = self.ask.choices?;
        let at = screen
            .region_row(usize::from(row))?
            .checked_sub(self.ask.top)?
            .checked_sub(first)?;
        (at < count && self.pager.is_none()).then(|| self.decide_key(decide::Key::Click(at), scene))
    }
}
