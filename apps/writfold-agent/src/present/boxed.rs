//! The decision box in the live session (#551, #966): when it has the
//! keys and what it paints.
use super::{Present, Size, Step};
use crate::inline::Inline;
use std::{io::Write, time::Instant};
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
    /// The box of the requests that wait.
    pub boxed: Option<decide::Box>,
    /// Which box that is, and which the operator asked for.
    nth: u64,
    pub goal: Opened,
    pub open: Opened,
    pub offer: Opened,
    pub review: Opened,
    /// The boxes there have been.
    boxes: u64,
    /// How many keys there were at the operator's last command.
    commanded: u64,
    /// The box of the last frame, when the operator asked for it.
    drawn: Option<(Front, Option<u64>)>,
    /// Where a press names a row: (line of the box, row of its tab).
    pub hits: Vec<(usize, usize)>,
    /// The live region's row where the box begins.
    pub top: usize,
    /// When the box of the last frame takes the keyboard, or keys that
    /// answer.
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

    /// The box the operator's last command asked for.
    pub fn opened(&mut self) -> Opened {
        Opened {
            nth: self.next(),
            asked: Some(self.commanded),
        }
    }

    /// A box that came by itself.
    pub fn came(&mut self) -> Opened {
        Opened {
            nth: self.next(),
            asked: None,
        }
    }

    /// The box of the last frame.
    #[cfg(test)]
    pub fn drawn_front(&self) -> Option<Front> {
        self.drawn.map(|drawn| drawn.0)
    }

    /// The operator gave a command: the box it opens is asked for as long as
    /// no key follows it.
    pub fn commanded(&mut self, keys: u64) {
        self.commanded = keys;
    }
}

/// The room a box has on the screen.
#[derive(Clone, Copy, Debug)]
pub(super) struct Place {
    pub room: Room,
    /// The screen without the agent rows.
    pub size: Size,
    /// The rows the status box and the goal's take under it.
    pub under: usize,
    /// The rows of the prompt and its list, under a box that waits.
    pub band: usize,
}

impl Place {
    /// The rows under the box as it is drawn.
    pub fn beneath(self, waits: bool) -> usize {
        self.under.saturating_add(self.taken(!waits))
    }

    /// The rows of the screen a box cannot have, besides the status box's:
    /// the prompt's while it waits.
    fn taken(self, holds: bool) -> usize {
        if holds { 0 } else { self.band }
    }

    /// The most rows of a box that waits.
    fn most(self) -> usize {
        let taken = self.under.saturating_add(self.band);
        self.size.height.saturating_sub(taken)
    }
}

impl Present {
    /// The one box in front, and when the operator asked for it. None when
    /// there is none, or its question was answered.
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
        if self.offering(scene) {
            return asked(self.ask.offer);
        }
        if self.reviewing(scene) {
            return asked(self.ask.review);
        }
        None
    }

    /// A box was answered or taken away: the prompt is back.
    pub(super) fn no_box(&mut self) {
        self.surface.set_box(None, false);
        self.shared.stands(None, None);
    }

    /// Whether the box in front has the keyboard.
    pub(super) fn holds(&self, scene: &Scene) -> bool {
        let front = self.front(scene).map(|(front, _)| front);
        front.is_some() && self.shared.holder() == front
    }

    /// The agent list, an opened agent or the prompts to rewind to are open.
    fn lists(&self) -> bool {
        self.picker.mode != Mode::Off || self.rewind.is_some()
    }

    /// The keyboard hears from here, and only from here, what the loop has
    /// open.
    pub(super) fn tell_lists(&self) {
        self.shared.lists(self.lists());
    }

    /// Whether what is open has the keys, and not the box by `ctrl+g`.
    fn listed(&self) -> bool {
        self.lists() && (self.picker.mode == Mode::Open || !self.shared.given())
    }

    /// A key for `to`, the box that had the keyboard when it was pressed. It
    /// answers no other: the queue may have moved since.
    pub(super) fn box_key(&mut self, (to, key): (Front, decide::Key), scene: &Scene) -> Step {
        let still = |present: &Self| present.front(scene).is_some_and(|(front, _)| front == to);
        if !still(self) || self.listed() {
            return Step::Continue;
        }
        let step = if self.asking_goal(scene) {
            self.goal_box_key(&key)
        } else if self.opening(scene) {
            self.open_box_key(&key)
        } else if self.offering(scene) {
            self.offer_key(&key)
        } else if self.reviewing(scene) {
            self.review_key(&key)
        } else {
            self.decide_key(key, scene)
        };
        // Answered, or the next question opened: that one is not on the
        // screen yet, and begins anew when it is.
        if step != Step::Continue || !still(self) {
            self.shared.stands(None, None);
        }
        step
    }

    /// A key for the box: moving and typing answer nothing.
    pub(super) fn decide_key(&mut self, key: decide::Key, scene: &Scene) -> Step {
        let Some(boxed) = self.ask.boxed.as_mut() else {
            return Step::Continue;
        };
        boxed.arm(true);
        boxed.tick(self.shared.now(), false);
        let replies = boxed.key(key, &scene.asks);
        self.shared.set_typing(boxed.typing(&scene.asks));
        if replies.is_empty() {
            Step::Continue
        } else {
            Step::Answer(replies)
        }
    }

    /// Follow the boxes: which is in front, whether it has the keyboard, and
    /// its rows. The rows it takes in the live region, none without one.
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
        self.shared.set_typing(false);
        let (room, size) = (place.room, place.size);
        let size = Size {
            height: size.height.saturating_sub(place.taken(holds)),
            ..size
        };
        // A goal's box, the box of open, the first start's, a report's.
        let painted = (self.paint_goal_box(room, holds))
            .or_else(|| self.paint_open_box(room, holds))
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

    /// Put these rows on the screen as the box in front: whole in the
    /// prompt's place, or over the prompt, as many as fit.
    fn put_box(
        &mut self,
        mut lines: Vec<Line>,
        (scene, place): (&Scene, Place),
        holds: bool,
    ) -> usize {
        self.ask.drawn = self.front(scene);
        if holds && !self.surface.boxed() {
            self.shared.gives();
        }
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
        // Between an answer and the engine's word on it nothing changes.
        let whole = holds || boxed.answered();
        if !holds {
            boxed.held = held;
        }
        boxed.arm(whole);
        boxed.tick(self.shared.now(), false);
        let taken = place.taken(whole);
        boxed.height = Some(place.size.height.saturating_sub(taken));
        boxed.goal = scene.goal().map(|goal| goal.shown().to_owned());
        boxed.bare = screen.theme().colourless();
        let unread = boxed.clone();
        boxed.laid(&scene.asks, place.room);
        self.shared.set_typing(boxed.typing(&scene.asks));
        self.shared.set_long(boxed.long());
        let name = |agent| scene.name(agent);
        let painted = boxed.paint(&scene.asks, &name, place.room);
        // Rows that were cut to make room for the prompt were not read.
        let cut = !whole && painted.lines.len() > place.most();
        self.ask.boxed = Some(if cut { unread } else { boxed });
        self.ask.hits = painted.hits;
        self.put_box(painted.lines, (scene, place), whole)
    }

    /// The frame is on the screen: the box in it stands from now on. One
    /// that takes the keyboard, or keys that answer, a while after its frame
    /// is drawn again then: with no turn running nothing else asks for a
    /// frame (#956).
    pub(super) fn drawn(&mut self, scene: &Scene) {
        self.files.list.drawn();
        let (front, asked) = self.ask.drawn.unzip();
        self.shared.stands(front, asked.flatten());
        // What was typed for a screen that gave way has ended (#1120).
        if scene.front().is_none() || self.shared.quiet() {
            self.shared.unhush();
        }
        let now = self.shared.now();
        let mut ripe = None;
        if let Some(boxed) = self.ask.boxed.as_mut() {
            boxed.tick(now, true);
            ripe = boxed.live_at().filter(|_| !boxed.answered());
        }
        if self.shared.soon() || self.shared.hush_stage() == 1 {
            let gives = self.shared.gives_at();
            ripe = ripe.into_iter().chain(gives).min();
        }
        self.ask.ripe = ripe;
        // A screen that covered the box is gone, or the second ended while the
        // frame was painted: the rows say who has the keyboard.
        let stale = self.front(scene).is_some() && self.holds(scene) == self.surface.waits();
        if stale || ripe.is_some_and(|at| at <= now) {
            self.clock.mark(Cause::Stream);
        }
    }

    /// Whether the box is due to be drawn again. Not while the reader has
    /// yet to look since the box had the keyboard: then a little later.
    pub(super) fn ripened(&mut self, now_ms: u64) -> bool {
        if self.ask.ripe.is_none_or(|at| at > now_ms) {
            return false;
        }
        self.ask.ripe = self.shared.gives_at().filter(|at| *at > now_ms);
        self.ask.ripe.is_none()
    }

    /// A press on one of the box's rows, made no earlier than `at`: it focuses, and a
    /// second press confirms. None when the press is not on one. A box that
    /// waits takes none.
    pub(super) fn click_choice<W: Write>(
        &mut self,
        (row, at): (u16, Instant),
        screen: &Inline<W>,
        scene: &Scene,
    ) -> Option<Step> {
        let line = screen
            .region_row(usize::from(row))?
            .checked_sub(self.ask.top)?;
        let hit = self.ask.hits.iter().find(|hit| hit.0 == line);
        let choice = hit.map(|hit| hit.1).filter(|_| self.pager.is_none())?;
        let Some(front) = self.shared.holder_at(at) else {
            return Some(Step::Continue);
        };
        Some(self.box_key((front, decide::Key::Click(choice)), scene))
    }
}
