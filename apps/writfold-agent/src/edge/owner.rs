//! Single-threaded screen-owner driver on the owner thread (#1796).
//!
//! Calls the Lean-proved `writfold_harness_view::owner::{step, due}` as the
//! single authority for who gets a key, keeping the step-0 guards (300 ms
//! wait for a command-asked box, paste/load prompt settlement, screen-closing
//! hush, and the Q7 in-flight key counter).
use super::look::ReaderWake;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use writfold_harness_view::keyboard::Front;
use writfold_harness_view::owner::{self, Event, Key, Out, QUIET, State};

/// Shorter quiet wait for a box the operator's command asked for when no key
/// followed the command.
const ASKED_MS: u64 = 300;
/// Difference between `QUIET` (1000 ms) and `ASKED_MS` (300 ms).
const ASKED_BOOST: u64 = QUIET - ASKED_MS;
/// Longest that keys dropped under a closing screen hold hush.
const HUSH_CAP_MS: u64 = 5_000;

/// What a key routed through the proved screen owner should do.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Route {
    Prompt,
    Box(Front),
    Taken,
    Given,
    Dropped,
    Late,
}

/// Owner-side screen state wrapping the Lean-proved [`owner::State`].
#[derive(Debug, Default)]
pub struct ScreenOwner {
    state: State,
    frame_n: u64,
    next_id: u64,
    front: Option<(Front, u64, Option<u64>)>,
    keys_counted: u64,
    hush: u8,
    hush_cap: Option<u64>,
    now_ms: u64,
    /// RFC Q7: keys arriving while a frame that gives is in flight
    /// (`said_of.is_some() && gave_of.is_none()`).
    pub in_flight_keys: u64,
}

impl ScreenOwner {
    pub fn now(&self) -> u64 {
        self.now_ms
    }

    pub fn tick_now(&mut self, now_ms: u64) {
        self.now_ms = self.now_ms.max(now_ms);
    }

    pub fn counted(&self) -> u64 {
        self.keys_counted
    }

    pub fn hush(&mut self) {
        self.hush = 1;
        self.hush_cap = None;
    }

    pub fn hush_stage(&self) -> u8 {
        self.hush
    }

    pub fn unhush(&mut self) {
        if self.hush == 1 {
            self.hush = 2;
        }
    }

    pub fn end_hush(&mut self) {
        self.hush = 0;
        self.hush_cap = None;
    }

    pub fn drop_hushed_key(&mut self, now: u64) {
        let cap = *self
            .hush_cap
            .get_or_insert_with(|| now.saturating_add(HUSH_CAP_MS));
        if now < cap {
            self.state.typed = Some(self.state.typed.map_or(now, |a| a.max(now)));
        }
    }

    /// Sync the real prompt emptiness and open-list flag into `owner::State`.
    /// When `put_at` is `Some(now)`, text was pasted or loaded without a key.
    pub fn sync_prompt(&mut self, draft_non_empty: bool, list_open: bool, put_at: Option<u64>) {
        if draft_non_empty && self.state.draft.is_empty() {
            self.state.draft.push(1);
        } else if !draft_non_empty && !self.state.draft.is_empty() {
            self.state.draft.clear();
        }
        let was_list = self.state.list;
        self.state.list = list_open;
        if was_list && !list_open {
            self.state.typed = Some(self.state.typed.map_or(self.now_ms, |a| a.max(self.now_ms)));
        }
        if let Some(now) = put_at {
            self.state.typed = Some(self.state.typed.map_or(now, |a| a.max(now)));
        }
        if let Some(b) = self.state.front.as_mut() {
            if draft_non_empty {
                b.waits = true;
            }
            let keep = b.held && !list_open;
            if !keep && (draft_non_empty || list_open || put_at.is_some()) {
                b.held = false;
                b.said = None;
                b.gave = None;
            }
        }
    }

    /// Sync which box (if any) stands in front, emitting `Asks` or `Gone`.
    pub fn sync_front(&mut self, front: Option<(Front, Option<u64>)>, now: u64) {
        self.tick_now(now);
        match (front, self.front) {
            (None, None) => {}
            (None, Some(_)) => {
                self.front = None;
                let (next, _) = owner::step(std::mem::take(&mut self.state), Event::Gone { now });
                self.state = next;
            }
            (Some((f, asked)), Some((cur, id, _))) if f == cur => {
                self.front = Some((f, id, asked));
            }
            (Some((f, asked)), _) => {
                self.next_id = self.next_id.saturating_add(1);
                let id = self.next_id;
                self.front = Some((f, id, asked));
                let (next, _) =
                    owner::step(std::mem::take(&mut self.state), Event::Asks { id, now });
                self.state = next;
            }
        }
    }

    /// Whether the current box was asked for by command and no key followed.
    fn is_asked(&self) -> bool {
        self.front
            .and_then(|(_, _, asked)| asked)
            .is_some_and(|k| k == self.keys_counted)
    }

    /// Effective timestamp for `Made` (boosts asked-for box by 700 ms).
    fn effective_now(&self, now: u64) -> u64 {
        if self.is_asked() {
            now.saturating_add(ASKED_BOOST)
        } else {
            now
        }
    }

    /// Step `Event::Made` before painting a frame; returns the frame number.
    pub fn made(&mut self, now: u64, covered: bool) -> u64 {
        self.tick_now(now);
        self.frame_n = self.frame_n.saturating_add(1);
        let n = self.frame_n;
        let saved_list = self.state.list;
        if covered {
            self.state.list = true;
        }
        let eff = self.effective_now(now);
        let (mut next, _) =
            owner::step(std::mem::take(&mut self.state), Event::Made { n, now: eff });
        if covered {
            next.list = saved_list;
        }
        self.state = next;
        n
    }

    /// Step `Event::Wrote` after frame `n` is on the terminal, syncing `wake`.
    pub fn wrote(&mut self, n: u64, now: u64, wake: &ReaderWake) {
        self.tick_now(now);
        let was_shown = self.state.front.and_then(|b| b.shown).is_some();
        let was_gave = owner::gave_of(&self.state).is_some();
        let (next, _) = owner::step(std::mem::take(&mut self.state), Event::Wrote { n, now });
        self.state = next;
        let now_shown = self.state.front.and_then(|b| b.shown).is_some();
        let now_gave = owner::gave_of(&self.state).is_some();
        wake.sync_box(self.state.front.is_some(), self.state.guard);
        if !was_shown && now_shown {
            wake.wake_box();
        }
        if !was_gave && now_gave {
            wake.gives();
        }
    }

    /// Hide any box while an overlay screen covers the session.
    pub fn hide_box(&mut self, now: u64, wake: &ReaderWake) {
        self.stood(now, wake);
    }

    pub fn back(&mut self, now: u64, wake: &ReaderWake) {
        self.tick_now(now);
        let (next, _) = owner::step(std::mem::take(&mut self.state), Event::Back { now });
        self.state = next;
        wake.sync_box(self.state.front.is_some(), self.state.guard);
    }

    pub fn stood(&mut self, now: u64, wake: &ReaderWake) {
        self.tick_now(now);
        let (next, _) = owner::step(std::mem::take(&mut self.state), Event::Stood { now });
        self.state = next;
        wake.sync_box(self.state.front.is_some(), self.state.guard);
    }

    pub fn press(&mut self, read: u64, opens_list: bool) {
        self.tick_now(read);
        if opens_list {
            let (next, _) = owner::step(std::mem::take(&mut self.state), Event::Press { read });
            self.state = next;
        }
    }

    /// Route one key through the proved `owner::step`.
    pub fn on_key(
        &mut self,
        key: &KeyEvent,
        (came, read): (u64, u64),
        covered: bool,
        (enters_list, closes_list): (bool, bool),
    ) -> Route {
        self.tick_now(read);
        if owner::said_of(&self.state).is_some() && owner::gave_of(&self.state).is_none() {
            self.in_flight_keys = self.in_flight_keys.saturating_add(1);
        }
        if covered {
            return Route::Prompt;
        }
        let toggles =
            key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('g');
        let plain_enter = key.code == KeyCode::Enter && key.modifiers.is_empty();
        let plain_char = matches!(key.code, KeyCode::Char(_))
            && !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        let mapped = if toggles {
            Key::Toggle
        } else if plain_enter {
            Key::Enter
        } else if enters_list {
            Key::Down
        } else if closes_list {
            Key::Esc
        } else if plain_char {
            Key::Char(1)
        } else {
            Key::Erase
        };
        let (next, out) = owner::step(
            std::mem::take(&mut self.state),
            Event::Key {
                key: mapped,
                came,
                read,
            },
        );
        self.state = next;
        match out {
            Out::Prompt => {
                self.keys_counted = self.keys_counted.saturating_add(1);
                Route::Prompt
            }
            Out::Box { .. } => self
                .front
                .map_or(Route::Prompt, |(front, _, _)| Route::Box(front)),
            Out::Taken => {
                self.keys_counted = self.keys_counted.saturating_add(1);
                Route::Taken
            }
            Out::Given => {
                self.keys_counted = self.keys_counted.saturating_add(1);
                Route::Given
            }
            Out::Nothing if mapped == Key::Toggle => Route::Late,
            Out::Nothing => Route::Dropped,
        }
    }

    /// Whether the frame currently being drawn shows the box with the keyboard.
    pub fn draws_holding(&self) -> bool {
        owner::said_of(&self.state).is_some()
    }

    /// Whether the box currently holds the keyboard on screen.
    pub fn holder(&self) -> Option<Front> {
        self.front
            .filter(|_| owner::gave_of(&self.state).is_some())
            .map(|(f, _, _)| f)
    }

    /// Whether the box held the keyboard at stamp `came`.
    pub fn holder_at(&self, came: u64) -> Option<Front> {
        self.front
            .filter(|_| self.state.front.is_some_and(|b| owner::has(&b, came)))
            .map(|(f, _, _)| f)
    }

    /// Whether `ctrl+g` gave the box the keyboard.
    pub fn given(&self) -> bool {
        self.state.front.is_some_and(|b| b.held)
    }

    /// Whether the box's quiet time has passed at `now`.
    pub fn quiet(&self, now: u64) -> bool {
        let eff = self.effective_now(now);
        self.state
            .front
            .is_some_and(|b| owner::quiet(&self.state, &b, eff))
    }

    /// Next deadline from the proved `owner::due`, adjusted for asked boxes.
    pub fn due(&self) -> Option<u64> {
        let raw = owner::due(&self.state)?;
        Some(if self.is_asked() {
            raw.saturating_sub(ASKED_BOOST)
        } else {
            raw
        })
    }

    /// Test helper: whether the box currently holds the keyboard on screen.
    #[cfg(test)]
    pub fn boxed(&self) -> bool {
        self.holder().is_some()
    }

    /// Test helper: whether `owner::State` sees a list open.
    #[cfg(test)]
    pub fn opened(&self) -> bool {
        self.state.list
    }

    /// Test helper: give a synthetic box the keyboard immediately via `Made`+`Wrote`.
    #[cfg(test)]
    pub fn give_box(&mut self, given: bool) {
        let wake = ReaderWake::new();
        self.sync_front(None, self.now_ms);
        if given {
            self.sync_front(Some((Front::default(), None)), self.now_ms);
            let n = self.made(self.now_ms, false);
            self.wrote(n, self.now_ms, &wake);
            let toggle = KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL);
            self.on_key(&toggle, (self.now_ms, self.now_ms), false, (false, false));
            let n = self.made(self.now_ms, false);
            self.wrote(n, self.now_ms, &wake);
        }
    }
}
