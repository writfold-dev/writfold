//! Who gets the next key: the prompt, or the box that stands in front.
//!
//! A pure machine, with no clock of its own. A box takes the keyboard in one
//! of two ways. By itself: only while the prompt has been empty since the
//! box's first frame, no list is open, and [`QUIET_MS`] have passed since
//! that frame and since the last key. Or with `ctrl+g`, which also gives it
//! back. Until then every key goes on to the prompt as if there were no box.
//!
//! Once the prompt has held anything, or the keyboard was given back, only
//! `ctrl+g` gives it to the box: a pause in typing never does.
//!
//! An Enter in the second after a key of a box, when the box is gone and no
//! other key came between, is dropped: it was pressed for the box, and would
//! send a draft that nobody finished.
//!
//! The law: a box is answered only by a key pressed after it had the
//! keyboard. The next question of a queue is a box of its own ([`Front`]),
//! so it never has the keyboard from the one before.
use crate::{
    cells::{Room, fit_line},
    line::{Line, Tone},
};

/// How long after its first frame, and after the last key, a box that came
/// by itself takes the keyboard.
pub const QUIET_MS: u64 = 1_000;
/// The same for a box the operator asked for, while no key was pressed since:
/// long enough that a key held down does not answer it.
pub const ASKED_MS: u64 = 300;

/// The one question that stands in front: which box, and which of the
/// questions it opened by itself.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Front {
    pub nth: u64,
    pub turn: u64,
}

/// A key as it was read.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Press {
    /// The earliest it can have been pressed, and when it was read.
    pub from: u64,
    pub to: u64,
    /// It is `ctrl+g`; it is Enter.
    pub toggles: bool,
    pub enter: bool,
    /// A screen over the session has the keys: the pager, `/usage`.
    pub over: bool,
}

/// Where a key goes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Goes {
    /// To the prompt and its lists, or the screen that is open.
    Prompt,
    Box(Front),
    /// `ctrl+g` gave the box the keyboard.
    Taken,
    /// `ctrl+g` gave it back to the prompt.
    Given,
    /// Nowhere: a `ctrl+g` that may be older than the box in front.
    Late,
    /// Nowhere: an Enter that was pressed for a box that is gone.
    Dropped,
}

/// The box in front, from its first frame.
#[derive(Clone, Copy, Debug)]
struct Standing {
    front: Front,
    shown: u64,
    /// The operator asked for it, when this many keys had been counted.
    asked: Option<u64>,
    /// `ctrl+g` gave it the keyboard.
    held: bool,
    /// Only `ctrl+g` gives it the keyboard.
    waits: bool,
    /// The program stood still since its last frame: its second begins again
    /// with the next one.
    unseen: bool,
}

/// Who has the keyboard.
#[derive(Clone, Copy, Debug, Default)]
pub struct Keyboard {
    front: Option<Standing>,
    /// A screen hides the box: nothing answers what is not seen.
    hidden: bool,
    /// The last key that did not go to a box, and how many there were.
    typed: Option<u64>,
    keys: u64,
    /// The last key went to a box, or was dropped after one: an Enter before
    /// this time is no key for the prompt. A click that answers sets nothing:
    /// the hand is on the mouse, so an Enter after it is meant.
    boxed: u64,
    /// The prompt holds something. A list is open, by the prompt's side and
    /// by the session's: each says only its own.
    text: bool,
    list: bool,
    opened: bool,
}

impl Keyboard {
    /// A frame with this box was drawn. `asked`: [`Self::keys`] as the
    /// operator's command for it was read; none for a box that came by itself.
    pub fn shows(&mut self, front: Front, asked: Option<u64>, now: u64) {
        self.hidden = false;
        if self.front.is_none_or(|standing| standing.front != front) {
            self.front = Some(Standing {
                front,
                shown: now,
                asked,
                held: false,
                waits: self.text,
                unseen: false,
            });
        }
        if let Some(front) = self.front.as_mut().filter(|front| front.unseen) {
            (front.shown, front.unseen) = (now, false);
        }
    }

    /// The box was answered, or is gone.
    pub fn clears(&mut self) {
        (self.front, self.hidden) = (None, false);
    }

    /// A screen covers the box.
    pub fn hides(&mut self) {
        self.hidden = true;
    }

    /// The program stood still for a while. A key read now may have been
    /// pressed at any time of it, so that time is none the box was seen in.
    pub fn lapses(&mut self) {
        if let Some(front) = self.front.as_mut() {
            front.unseen = true;
        }
    }

    /// Whether the box waits for a frame since the program stood still.
    pub fn unseen(&self) -> bool {
        !self.hidden && self.front.is_some_and(|front| front.unseen)
    }

    /// How many keys did not go to a box.
    pub fn keys(&self) -> u64 {
        self.keys
    }

    fn count(&mut self, at: u64) {
        self.boxed = 0;
        self.typed = self.typed.max(Some(at));
        self.keys = self.keys.saturating_add(1);
    }

    /// Whether the box has had [`QUIET_MS`] with no key, whatever the prompt
    /// holds. Without a box, no.
    pub fn quiet(&self, now: u64) -> bool {
        self.quiet_at().is_some_and(|at| now >= at)
    }

    /// When that is, if no key comes before. None while the box waits for a
    /// frame.
    pub fn quiet_at(&self) -> Option<u64> {
        let front = self.front.filter(|front| !front.unseen)?;
        let last = self.typed.map_or(front.shown, |at| at.max(front.shown));
        let quiet = last.saturating_add(QUIET_MS);
        let asked = front.asked == Some(self.keys);
        let sooner = front.shown.saturating_add(ASKED_MS);
        Some(if asked { quiet.min(sooner) } else { quiet })
    }

    /// Whether a list is open, by either side's word.
    fn listing(&self) -> bool {
        self.list || self.opened
    }

    fn has(&self, now: u64) -> bool {
        self.front.is_some_and(|front| {
            let empty = !front.waits && !self.text && !self.listing();
            front.held || (empty && self.quiet(now))
        })
    }

    /// Whether the box has the keyboard at `now`.
    pub fn holds(&self, now: u64) -> bool {
        !self.hidden && self.has(now)
    }

    /// The box in front, while it has the keyboard.
    pub fn holder(&self, now: u64) -> Option<Front> {
        (self.front.map(|front| front.front)).filter(|_| self.holds(now))
    }

    /// Whether the box takes the keyboard by itself if no key comes: its row
    /// then changes with nothing else to ask for a frame.
    pub fn soon(&self, now: u64) -> bool {
        let could = |front: Standing| !front.waits && !self.text && !self.listing();
        !self.hidden && self.front.is_some_and(could) && !self.has(now)
    }

    /// Where this key goes, and what follows from it.
    pub fn press(&mut self, press: Press) -> Goes {
        if press.over {
            // A box read in the pager has the keyboard when that is closed.
            if !self.has(press.from) {
                self.count(press.to);
            }
            return Goes::Prompt;
        }
        let holds = self.holds(press.from);
        let shown = !self.hidden;
        if let Some(front) = self.front.as_mut().filter(|_| shown) {
            let before = front.unseen || press.from < front.shown;
            if press.toggles && !holds && before {
                // It may have been for the box before: the Enter after it is
                // nobody's.
                self.count(press.to);
                self.boxed = press.to.saturating_add(ASKED_MS);
                return Goes::Late;
            }
            if press.toggles {
                (front.held, front.waits) = (!holds, true);
                self.count(press.to);
                return if holds { Goes::Given } else { Goes::Taken };
            }
            if holds {
                self.boxed = press.to.saturating_add(QUIET_MS);
                return Goes::Box(front.front);
            }
        }
        let until = self.boxed;
        self.count(press.to);
        if press.enter && press.from < until {
            // One held down stays dropped.
            self.boxed = until.max(press.to.saturating_add(ASKED_MS));
            return Goes::Dropped;
        }
        Goes::Prompt
    }

    /// The prompt as it stands after a key: whether it holds anything, and
    /// whether a list is open.
    pub fn prompt(&mut self, text: bool, list: bool) {
        (self.text, self.list) = (text, list);
        if let Some(front) = self.front.as_mut() {
            front.waits |= text;
        }
    }

    /// The session's own word: a list is open, or none is. When one closes the
    /// box waits as after a key: one pressed for the list is not its.
    pub fn lists(&mut self, open: bool, now: u64) {
        if self.opened && !open {
            self.typed = self.typed.max(Some(now));
        }
        self.opened = open;
    }

    /// The box in front, whoever has the keyboard.
    pub fn front(&self) -> Option<Front> {
        self.front.map(|front| front.front)
    }

    /// Whether a box stands in front, seen or not, or one has just gone and an
    /// Enter may still be meant for it: how old a key is matters then.
    pub fn stands(&self, now: u64) -> bool {
        self.front.is_some() || now < self.boxed
    }

    /// The session's last word on its lists.
    pub fn opened(&self) -> bool {
        self.opened
    }

    /// Whether `ctrl+g` gave the box in front the keyboard.
    pub fn given(&self) -> bool {
        self.front.is_some_and(|front| front.held)
    }

    /// Something was put in the prompt, by a paste or by the session: the
    /// keyboard is the prompt's.
    pub fn puts(&mut self, at: u64) {
        self.count(at);
        self.text = true;
        if let Some(front) = self.front.as_mut() {
            (front.held, front.waits) = (false, true);
        }
    }

    /// A key that was dropped and reached nothing: it counts as one, but for
    /// no longer than `cap` after the box was shown.
    pub fn dropped(&mut self, at: u64, cap: u64) {
        let front = self.front;
        if front.is_none_or(|front| at < front.shown.saturating_add(cap)) {
            self.count(at);
        }
    }
}

/// The last row of a box that does not have the keyboard.
pub fn row(room: Room) -> Line {
    let mut line = Line::new(Tone::Faint, "└─ ");
    line.push(Tone::Warn, "ctrl+g to answer");
    line.push(Tone::Dim, " · keys go to the prompt");
    fit_line(line, room)
}

/// The rows of a waiting box that fit `most`: its first ones and its last,
/// which says how to answer.
pub fn cut(mut rows: Vec<Line>, most: usize) -> Vec<Line> {
    let most = most.max(2);
    if rows.len() > most
        && let Some(last) = rows.pop()
    {
        rows.truncate(most.saturating_sub(1));
        rows.push(last);
    }
    rows
}

#[cfg(test)]
mod tests;
