//! Pure step and deadline functions matching `Calculus.Screen` (`proofs/owner/Owner.lean`).
use super::{Box, Event, HOLD, Key, MAX_CANDIDATES, Out, QUIET, State, Ui};

/// Whether `QUIET` has passed since `last` (or there was no previous key).
pub fn past(last: Option<u64>, t: u64) -> bool {
    last.is_none_or(|a| a.saturating_add(QUIET) <= t)
}

/// The box has had its quiet time at `t`.
pub fn quiet(s: &Ui, b: &Box, t: u64) -> bool {
    b.shown
        .is_some_and(|sh| sh.saturating_add(QUIET) <= t && past(s.typed, t))
}

/// A frame made at `t` may draw the box as having the keyboard.
pub fn ripe(s: &Ui, b: &Box, t: u64) -> bool {
    !s.list && (b.held || (!b.waits && s.draft.is_empty() && quiet(s, b, t)))
}

/// The key came after a frame that drew the box as having the keyboard was on
/// the terminal. A key that may be older counts as older.
pub fn has(b: &Box, came: u64) -> bool {
    b.gave.is_some_and(|g| g <= came)
}

/// The key came after the box's first frame was on the terminal.
pub fn seen(b: &Box, came: u64) -> bool {
    b.shown.is_some_and(|sh| sh <= came)
}

/// An Enter that may be older than the end of the guard reaches nothing.
/// Every other key goes on.
pub fn drops(s: &Ui, key: Key, came: u64) -> bool {
    key == Key::Enter && s.guard.is_some_and(|g| came < g)
}

/// The guard, no earlier than `t`.
fn raise(g: Option<u64>, t: u64) -> Option<u64> {
    Some(g.map_or(t, |a| a.max(t)))
}

/// The state after an Enter that was dropped: the guard holds for a while
/// from its reading, so an Enter that is held down stays dropped.
fn bounced(mut s: Ui, read: u64) -> Ui {
    s.guard = raise(s.guard, read.saturating_add(HOLD));
    s
}

/// The state after a `ctrl+g` that did nothing: the Enter that follows it is
/// nobody's.
fn early(mut s: Ui, read: u64) -> Ui {
    s.guard = raise(s.guard, read.saturating_add(HOLD));
    s
}

/// The terminal shows the box with the keyboard, or a frame that draws it so
/// is on its way.
pub fn lit(b: &Box) -> bool {
    b.gave.is_some() || b.said.is_some()
}

/// The guard after the box in front went.
fn went(s: &Ui, now: u64) -> Option<u64> {
    match s.front {
        None => s.guard,
        Some(b) if lit(&b) => Some(now.saturating_add(QUIET)),
        Some(_) => s.guard,
    }
}

fn count(mut s: Ui, t: u64) -> Ui {
    s.typed = Some(s.typed.map_or(t, |a| a.max(t)));
    s
}

/// The box keeps the keyboard through a key that went to the prompt only if
/// `ctrl+g` gave it, and never under a list.
fn keeps(s: &Ui, b: &Box) -> bool {
    b.held && !s.list
}

/// The box after the prompt changed.
fn settled(s: &Ui, b: Box) -> Box {
    let keep = keeps(s, &b);
    Box {
        waits: b.waits || !s.draft.is_empty(),
        held: b.held && !s.list,
        said: if keep { b.said } else { None },
        gave: if keep { b.gave } else { None },
        ..b
    }
}

fn settle(mut s: Ui) -> Ui {
    let next_box = s.front.map(|b| settled(&s, b));
    s.front = next_box;
    s
}

fn edit(key: Key, mut s: Ui) -> Ui {
    match key {
        Key::Char(c) => s.draft.push(c),
        Key::Erase => {
            s.draft.pop();
        }
        Key::Enter => s.draft.clear(),
        Key::Down => s.list = true,
        Key::Esc => s.list = false,
        Key::Toggle => {}
    }
    s
}

fn fresh(mut s: Ui, id: u64) -> Ui {
    let waits = !s.draft.is_empty();
    s.front = Some(Box {
        id,
        drew: None,
        shown: None,
        held: false,
        waits,
        said: None,
        gave: None,
    });
    s
}

/// The box after frame `n` was made from this state. A frame that draws it
/// as waiting takes the keyboard from it.
fn drawn(s: &Ui, b: Box, n: u64, now: u64) -> Box {
    let is_ripe = ripe(s, &b, now);
    Box {
        drew: b.drew.or(Some(n)),
        said: if is_ripe { b.said.or(Some(n)) } else { None },
        gave: if is_ripe { b.gave } else { None },
        ..b
    }
}

/// The box after the word that frame `n` is on the terminal.
fn heard(b: Box, n: u64, now: u64) -> Box {
    let shown = b
        .shown
        .or_else(|| b.drew.and_then(|m| (n >= m).then_some(now)));
    let gave = b
        .gave
        .or_else(|| b.said.and_then(|m| (m <= n).then_some(now)));
    Box { shown, gave, ..b }
}

/// The box starts again: nothing on the terminal is known to show it.
fn again(b: Box) -> Box {
    Box {
        drew: None,
        shown: None,
        said: None,
        gave: None,
        ..b
    }
}

/// The box after the program stood still: one that `ctrl+g` gave the
/// keyboard keeps it; one that came by itself earns it again.
fn returned(b: Box) -> Box {
    if b.held { b } else { again(b) }
}

/// Where a key goes that is not dropped.
fn route(mut s: Ui, key: Key, came: u64, read: u64) -> (Ui, Out) {
    let Some(b) = s.front else {
        return (settle(edit(key, count(s, read))), Out::Prompt);
    };
    if key == Key::Toggle {
        if !seen(&b, came) {
            return (early(s, read), Out::Nothing);
        }
        if b.held || b.gave.is_some() {
            s.front = Some(Box {
                held: false,
                waits: true,
                said: None,
                gave: None,
                ..b
            });
            return (count(s, read), Out::Given);
        }
        s.list = false;
        s.front = Some(Box {
            held: true,
            waits: true,
            ..b
        });
        return (count(s, read), Out::Taken);
    }
    if has(&b, came) {
        return (s, Out::Box { id: b.id, key });
    }
    (settle(edit(key, count(s, read))), Out::Prompt)
}

/// Where an event goes, and the state after it (`Calculus.Screen.step`).
pub fn step(mut s: State, event: Event) -> (State, Out) {
    match event {
        Event::Key { key, came, read } => {
            if drops(&s, key, came) {
                (bounced(s, read), Out::Nothing)
            } else {
                route(s, key, came, read)
            }
        }
        Event::Press { read } => {
            let mut next = count(s, read);
            next.list = true;
            (settle(next), Out::Prompt)
        }
        Event::Asks { id, now } => match s.front {
            None => (fresh(s, id), Out::Nothing),
            Some(b) if b.id == id => (s, Out::Nothing),
            Some(_) => {
                s.guard = went(&s, now);
                (fresh(s, id), Out::Nothing)
            }
        },
        Event::Made { n, now } => {
            let next_box = s.front.map(|b| drawn(&s, b, n, now));
            s.front = next_box;
            (s, Out::Nothing)
        }
        Event::Wrote { n, now } => {
            s.front = s.front.map(|b| heard(b, n, now));
            (s, Out::Nothing)
        }
        Event::Back { now } => {
            s.front = s.front.map(again);
            s.guard = raise(s.guard, now);
            (s, Out::Nothing)
        }
        Event::Stood { now: _ } => {
            s.front = s.front.map(returned);
            (s, Out::Nothing)
        }
        Event::Gone { now } => {
            s.guard = went(&s, now);
            s.front = None;
            (s, Out::Nothing)
        }
    }
}

/// The events of a session, in the order of the one queue (`Calculus.Screen.run`).
pub fn run(mut s: State, events: impl IntoIterator<Item = Event>) -> (State, Vec<Out>) {
    let mut outs = Vec::new();
    for event in events {
        let (next, out) = step(s, event);
        s = next;
        outs.push(out);
    }
    (s, outs)
}

/// The time from which a frame may draw the box as having the keyboard if
/// nothing comes; `None` when no time changes what a frame draws
/// (`Calculus.Screen.due`).
pub fn due(s: &State) -> Option<u64> {
    let b = s.front?;
    if b.gave.is_some() || b.said.is_some() || b.held || b.waits || !s.draft.is_empty() || s.list {
        return None;
    }
    let sh = b.shown?;
    let sh_due = sh.saturating_add(QUIET);
    Some(match s.typed {
        None => sh_due,
        Some(a) => sh_due.max(a.saturating_add(QUIET)),
    })
}

/// The frame time that gave the box the keyboard, if one did.
pub fn gave_of(s: &Ui) -> Option<u64> {
    s.front.and_then(|b| b.gave)
}

/// The first frame number that drew the box as having the keyboard, if the
/// last frame did.
pub fn said_of(s: &Ui) -> Option<u64> {
    s.front.and_then(|b| b.said)
}

/// Whether the box waits for `ctrl+g` and does not have the keyboard
/// (`Calculus.Screen.Locked`).
pub fn locked(s: &Ui) -> bool {
    s.front
        .is_some_and(|b| b.waits && !b.held && b.gave.is_none() && b.said.is_none())
}

/// The reachable-state invariant `Calculus.Screen.Sound`.
pub fn sound(s: &Ui) -> bool {
    s.front.is_none_or(|b| {
        !(b.gave.is_some() || b.said.is_some())
            || (!s.list && (b.held || (!b.waits && s.draft.is_empty())))
    })
}

/// The reachable-state invariant `Calculus.Screen.Drawn`.
pub fn drawn_inv(s: &Ui) -> bool {
    s.front.is_none_or(|b| b.gave.is_none() || b.said.is_some())
}

/// Bounded candidate slice inspected by a single step: at most
/// [`MAX_CANDIDATES`] entries, reading no file (#1795).
pub fn bounded_candidates<T>(candidates: &[T]) -> &[T] {
    let limit = candidates.len().min(MAX_CANDIDATES);
    candidates.get(..limit).unwrap_or(&[])
}

/// Match candidates within a single step, inspecting at most
/// [`MAX_CANDIDATES`] items and performing no IO (#1795).
pub fn match_candidates<T>(candidates: &[T], mut predicate: impl FnMut(&T) -> bool) -> Vec<&T> {
    bounded_candidates(candidates)
        .iter()
        .filter(|item| predicate(item))
        .collect()
}
