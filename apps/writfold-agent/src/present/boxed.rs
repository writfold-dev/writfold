//! The decision box in the live session (#551, #966, #1796): driven by the
//! Lean-proved screen owner (`owner::step` / `owner::due`).
use super::{Present, Size, Step};
use crate::inline::Inline;
use std::io::Write;
use writfold_harness_view::cells::Room;
use writfold_harness_view::{
    clock::Cause,
    decide,
    keyboard::{self, Front},
    line::Line,
    picker::Mode,
    scene::Scene,
};

/// What the live session knows of the boxes that stand in the prompt's place.
#[derive(Default)]
pub(super) struct Asking {
    pub boxed: Option<decide::Box>,
    nth: u64,
    pub goal: Opened,
    pub open: Opened,
    pub send: Opened,
    pub offer: Opened,
    pub review: Opened,
    boxes: u64,
    commanded: u64,
    drawn: Option<(Front, Option<u64>)>,
    pub hits: Vec<(usize, usize)>,
    pub top: usize,
    pub ripe: Option<u64>,
}

/// A box that is no request: which it is, and how many keys there were at
/// the command that asked for it; none when none did.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Opened {
    nth: u64,
    asked: Option<u64>,
}

impl Opened {
    fn front(self) -> Front {
        Front {
            nth: self.nth,
            turn: 0,
        }
    }
}

impl Asking {
    fn next(&mut self) -> u64 {
        self.boxes = self.boxes.saturating_add(1);
        self.boxes
    }

    pub fn opened(&mut self) -> Opened {
        Opened {
            nth: self.next(),
            asked: Some(self.commanded),
        }
    }

    pub fn came(&mut self) -> Opened {
        Opened {
            nth: self.next(),
            asked: None,
        }
    }

    #[cfg(test)]
    pub fn drawn_front(&self) -> Option<Front> {
        self.drawn.map(|drawn| drawn.0)
    }

    pub fn commanded(&mut self, keys: u64) {
        self.commanded = keys;
    }
}

/// The room a box has on the screen.
#[derive(Clone, Copy, Debug)]
pub(super) struct Place {
    pub room: Room,
    pub size: Size,
    pub under: usize,
    pub band: usize,
}

impl Place {
    pub fn beneath(self, waits: bool) -> usize {
        self.under.saturating_add(self.taken(!waits))
    }

    fn taken(self, holds: bool) -> usize {
        if holds { 0 } else { self.band }
    }

    fn most(self) -> usize {
        let taken = self.under.saturating_add(self.band);
        self.size.height.saturating_sub(taken)
    }
}

impl Present {
    fn front(&self, scene: &Scene) -> Option<(Front, Option<u64>)> {
        let asked = |opened: Opened| Some((opened.front(), opened.asked));
        if scene.front().is_some() {
            let boxed = self.ask.boxed.as_ref().filter(|boxed| !boxed.answered())?;
            let front = Front {
                nth: self.ask.nth,
                turn: boxed.opened(),
            };
            return Some((front, None));
        }
        if self.asking_goal(scene) {
            return asked(self.ask.goal);
        }
        if self.opening(scene) {
            return asked(self.ask.open);
        }
        if super::open::sending_provider(self, scene) {
            return asked(self.ask.send);
        }
        if self.offering(scene) {
            return asked(self.ask.offer);
        }
        if self.reviewing(scene) {
            return asked(self.ask.review);
        }
        None
    }

    /// Ensure `ask.boxed` exists when a request is in front so `front(scene)`
    /// is known before `Event::Made`.
    fn ensure_request_box(&mut self, scene: &Scene) {
        if scene.front().is_some() {
            if self.ask.boxed.is_none() {
                self.ask.nth = self.ask.next();
                let held = !self.surface.draft_empty();
                self.ask.boxed = Some(decide::Box::new(&scene.asks, held));
            }
            if let Some(boxed) = self.ask.boxed.as_mut() {
                boxed.sync(&scene.asks);
            }
        } else {
            self.ask.boxed = None;
        }
    }

    /// Sync the proved screen owner and step `Event::Made` before painting.
    pub(super) fn begin_frame(&mut self, now_ms: u64, scene: &Scene) -> u64 {
        self.ensure_request_box(scene);
        let front = self.front(scene);
        self.owner
            .sync_prompt(self.reader.draft_non_empty(), self.lists(), None);
        self.owner.sync_front(front, now_ms);
        self.owner.made(now_ms, false)
    }

    /// A box was answered or taken away: the prompt is back.
    pub(super) fn no_box(&mut self) {
        self.surface.set_box(None, false);
        let now = self.owner.now();
        self.owner.sync_front(None, now);
        self.reader_wake.sync_box(false, self.owner.due());
    }

    /// Whether the box in front is drawn as having the keyboard on this frame.
    pub(super) fn holds(&self, scene: &Scene) -> bool {
        let front = self.front(scene).map(|(front, _)| front);
        front.is_some() && self.owner.draws_holding()
    }

    /// The agent list, an opened agent or the prompts to rewind to are open.
    pub(super) fn lists(&self) -> bool {
        self.picker.mode != Mode::Off || self.rewind.is_some()
    }

    /// Sync open-list state into the proved screen owner.
    pub(super) fn tell_lists(&mut self) {
        self.owner
            .sync_prompt(self.reader.draft_non_empty(), self.lists(), None);
    }

    /// Whether what is open has the keys, and not the box by `ctrl+g`.
    fn listed(&self) -> bool {
        self.lists() && (self.picker.mode == Mode::Open || !self.owner.given())
    }

    /// A key for `to`, the box that had the keyboard when it was pressed.
    pub(super) fn box_key(&mut self, (to, key): (Front, decide::Key), scene: &Scene) -> Step {
        let still = |present: &Self| present.front(scene).is_some_and(|(front, _)| front == to);
        if !still(self) || self.listed() {
            return Step::Continue;
        }
        let step = if self.asking_goal(scene) {
            self.goal_box_key(&key)
        } else if self.opening(scene) {
            self.open_box_key(&key)
        } else if super::open::sending_provider(self, scene) {
            super::open::send_box_key(self, &key)
        } else if self.offering(scene) {
            super::offer::offer_key(self, &key)
        } else if self.reviewing(scene) {
            self.review_key(&key)
        } else {
            self.decide_key(key, scene)
        };
        if step != Step::Continue || !still(self) {
            let now = self.owner.now();
            self.owner.sync_front(None, now);
        }
        step
    }

    /// A key for the box: moving and typing answer nothing.
    pub(super) fn decide_key(&mut self, key: decide::Key, scene: &Scene) -> Step {
        let Some(boxed) = self.ask.boxed.as_mut() else {
            return Step::Continue;
        };
        boxed.arm(true);
        boxed.tick(self.owner.now(), false);
        let replies = boxed.key(key, &scene.asks);
        self.local.typing = boxed.typing(&scene.asks);
        if replies.is_empty() {
            Step::Continue
        } else {
            Step::Answer(replies)
        }
    }

    /// Follow the boxes: which is in front, whether it has the keyboard, and
    /// its rows.
    pub(super) fn decide<W: Write>(
        &mut self,
        scene: &Scene,
        place: Place,
        screen: &mut Inline<W>,
    ) -> usize {
        self.ask.hits.clear();
        if scene.front().is_some() {
            return self.decide_requests(scene, place, screen);
        }
        self.ask.boxed = None;
        let holds = self.holds(scene);
        self.local.typing = false;
        let (room, size) = (place.room, place.size);
        let size = Size {
            height: size.height.saturating_sub(place.taken(holds)),
            ..size
        };
        let painted = (self.paint_goal_box(room, holds))
            .or_else(|| self.paint_open_box(room, holds))
            .or_else(|| super::open::paint_send_box(self, room, holds))
            .or_else(|| self.paint_offer((room, size), holds))
            .or_else(|| self.paint_review((room, size), holds));
        match painted {
            Some(lines) => self.put_box(lines, (scene, place), holds),
            None => {
                self.ask.drawn = None;
                self.surface.set_box(None, false);
                0
            }
        }
    }

    fn put_box(
        &mut self,
        mut lines: Vec<Line>,
        (scene, place): (&Scene, Place),
        holds: bool,
    ) -> usize {
        self.ask.drawn = self.front(scene);
        if !holds {
            lines = keyboard::cut(lines, place.most());
        }
        let rows = lines.len();
        self.surface.set_box(Some(lines), !holds);
        rows
    }

    fn decide_requests<W: Write>(
        &mut self,
        scene: &Scene,
        place: Place,
        screen: &mut Inline<W>,
    ) -> usize {
        let held = !self.surface.draft_empty();
        if self.ask.boxed.is_none() {
            self.ask.nth = self.ask.next();
        }
        let mut boxed =
            (self.ask.boxed.take()).unwrap_or_else(|| decide::Box::new(&scene.asks, held));
        boxed.sync(&scene.asks);
        self.ask.boxed = Some(boxed.clone());
        let holds = self.holds(scene);
        let whole = holds || boxed.answered();
        if !holds {
            boxed.held = held;
        }
        boxed.arm(whole);
        boxed.tick(self.owner.now(), false);
        let taken = place.taken(whole);
        boxed.height = Some(place.size.height.saturating_sub(taken));
        boxed.goal = scene.goal().map(|goal| goal.shown().to_owned());
        boxed.bare = screen.theme().colourless();
        let unread = boxed.clone();
        boxed.laid(&scene.asks, place.room);
        self.local.typing = boxed.typing(&scene.asks);
        self.local.long = boxed.long();
        let name = |agent| scene.name(agent);
        let painted = boxed.paint(&scene.asks, &name, place.room);
        let cut = !whole && painted.lines.len() > place.most();
        self.ask.boxed = Some(if cut { unread } else { boxed });
        self.ask.hits = painted.hits;
        self.put_box(painted.lines, (scene, place), whole)
    }

    /// Synchronous frame completion (unit/benchmark path without a writer thread).
    pub(super) fn drawn(&mut self, frame_n: u64, now_ms: u64, scene: &Scene) {
        self.files.list.drawn();
        self.wrote(frame_n, now_ms, scene);
    }

    /// Frame `frame_n` is on the terminal (`Input::Wrote` from the writer thread
    /// or synchronous `drawn`): step `Event::Wrote` in the proved screen owner
    /// and compute the next ripe deadline without marking `FrameClock` dirty
    /// unless a box actually changed armed state (`FramesHaveCauses`).
    pub(super) fn wrote(&mut self, frame_n: u64, now_ms: u64, scene: &Scene) {
        self.owner.wrote(frame_n, now_ms, &self.reader_wake);
        if scene.front().is_none() || self.owner.quiet(now_ms) {
            self.owner.unhush();
        }
        let mut ripe = self.owner.due();
        if let Some(boxed) = self.ask.boxed.as_mut() {
            boxed.tick(now_ms, true);
            let live = boxed.live_at().filter(|_| !boxed.answered());
            ripe = ripe.into_iter().chain(live).min();
        }
        self.ask.ripe = ripe;
        let stale =
            self.front(scene).is_some() && self.owner.draws_holding() == self.surface.waits();
        if stale || ripe.is_some_and(|at| at <= now_ms) {
            self.clock.mark(Cause::Stream);
        }
    }

    /// Whether the box is due to be drawn again.
    pub(super) fn ripened(&mut self, now_ms: u64) -> bool {
        if self.ask.ripe.is_none_or(|at| at > now_ms) {
            return false;
        }
        self.ask.ripe = self.owner.due().filter(|at| *at > now_ms);
        self.ask.ripe.is_none()
    }

    /// A press on one of the box's rows, made no earlier than `came_ms`.
    pub(super) fn click_choice<W: Write>(
        &mut self,
        (row, came_ms): (u16, u64),
        screen: &Inline<W>,
        scene: &Scene,
    ) -> Option<Step> {
        let line = screen
            .region_row(usize::from(row))?
            .checked_sub(self.ask.top)?;
        let hit = self.ask.hits.iter().find(|hit| hit.0 == line);
        let choice = hit.map(|hit| hit.1).filter(|_| self.pager.is_none())?;
        let Some(front) = self.owner.holder_at(came_ms) else {
            return Some(Step::Continue);
        };
        Some(self.box_key((front, decide::Key::Click(choice)), scene))
    }
}
