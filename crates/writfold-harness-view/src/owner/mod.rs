//! One owner of the screen: who gets a key as one pure step over one state
//! (#1795, RFC `2026-12-27-one-owner-of-the-screen`).
//!
//! This module is the exact Rust implementation of `Calculus.Screen`, whose
//! 59 theorems (42 laws and 17 equations/lemmas) and 34 planted-mistake
//! mutants live in `proofs/owner/`.
//!
//! Two total, IO-free, clock-free decisions over one state:
//! - [`step`] (and [`run`]): where an event goes, with the prompt draft, open
//!   list flag, box in front, last key time, and Enter guard in one [`State`].
//!   Making a frame ([`Event::Made`]) and hearing that it is on the terminal
//!   ([`Event::Wrote`]) are two separate events.
//! - [`due`]: the single deadline from which a frame may draw something new
//!   with no further event, or `None` when the loop may sleep with no timer.
//!
//! A step's candidate work is strictly bounded to [`MAX_CANDIDATES`] (1,024)
//! and reads no file.

mod step;

#[cfg(test)]
mod guard_tests;
#[cfg(test)]
mod laws_tests;
#[cfg(test)]
mod property_tests;
#[cfg(test)]
mod wiring_tests;

pub use step::{
    bounded_candidates, drawn_inv, drops, due, gave_of, has, lit, locked, match_candidates, past,
    quiet, ripe, run, said_of, seen, sound, step,
};

/// How long (ms) after its first frame, and after the last key, a frame may
/// draw a box that came by itself as having the keyboard; and how long an
/// Enter is dropped after a box went.
pub const QUIET: u64 = 1_000;

/// How long (ms) an Enter stays dropped after an Enter that was dropped, and
/// after a `ctrl+g` that did nothing.
pub const HOLD: u64 = 300;

/// Maximum number of candidates a single pure step may match (#1795).
/// Larger walks and matches stay off the owner step on the names thread.
pub const MAX_CANDIDATES: usize = 1_024;

/// The box in front (`Calculus.Screen.Box`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Box {
    pub id: u64,
    /// The first frame that was made with it.
    pub drew: Option<u64>,
    /// When a frame with it was first on the terminal.
    pub shown: Option<u64>,
    /// `ctrl+g` asked the keyboard for it.
    pub held: bool,
    /// Only `ctrl+g` gives it the keyboard.
    pub waits: bool,
    /// The first of the frames made since, that all drew it as having the
    /// keyboard; `None` when the last frame made drew it as waiting.
    pub said: Option<u64>,
    /// When a frame that drew it as having the keyboard was on the terminal;
    /// `None` while the terminal says that keys go to the prompt.
    pub gave: Option<u64>,
}

/// All that a key is judged by, in one place (`Calculus.Screen.Ui`).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Ui {
    pub draft: Vec<u64>,
    /// A list is open over the prompt.
    pub list: bool,
    /// The box in front (`box` in `Calculus.Screen`).
    pub front: Option<Box>,
    /// When the last key that did not go to a box was read.
    pub typed: Option<u64>,
    /// Until when an Enter is dropped: a second after a box went that the
    /// terminal showed with the keyboard.
    pub guard: Option<u64>,
}

/// Alias for [`Ui`], the single state owned by the screen step.
pub type State = Ui;

/// The resting screen state: empty draft, no list, no box, no timers.
pub fn idle() -> State {
    State::default()
}

/// A terminal key (`Calculus.Screen.Key`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Key {
    Char(u64),
    Erase,
    Enter,
    Down,
    Esc,
    /// `ctrl+g`
    Toggle,
}

/// An event arriving on the single screen queue (`Calculus.Screen.Event`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    /// A key, the earliest it can have come (`came`), and when it was read.
    Key { key: Key, came: u64, read: u64 },
    /// A pointer press on a row that opens a list.
    Press { read: u64 },
    /// A box comes in front.
    Asks { id: u64, now: u64 },
    /// The owner made frame `n` from this state.
    Made { n: u64, now: u64 },
    /// The writer's word: frame `n` is on the terminal.
    Wrote { n: u64, now: u64 },
    /// The terminal is ours again: it was lent, or the program was stopped
    /// and goes on. What it shows is not known to be a frame of ours, nor
    /// what was typed meanwhile.
    Back { now: u64 },
    /// The program stood still, with the terminal its own.
    Stood { now: u64 },
    /// The box is answered or gone.
    Gone { now: u64 },
}

/// Where an event went (`Calculus.Screen.Out`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Out {
    /// The prompt, or the list over it.
    Prompt,
    /// The box takes the key as its answer.
    Box { id: u64, key: Key },
    /// `ctrl+g` asked the keyboard for the box.
    Taken,
    /// `ctrl+g` gave the keyboard back to the prompt.
    Given,
    /// No key target (non-key event, dropped Enter, or stale `ctrl+g`).
    Nothing,
}
