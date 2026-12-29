//! Wiring, differential, and bounded-work tests for `owner` (#1795, #1396).
//!
//! Holds `owner::step` and `keyboard::Keyboard` equal on the shared contract
//! (backing the `second` entry in `owners.toml`), verifies that a single step
//! inspects at most `MAX_CANDIDATES` (1,024) candidates and reads no file, and
//! checks the public entry points exported by `writfold_harness_view::owner`.
use super::*;
use crate::keyboard::{Front, Goes, Keyboard, Press, QUIET_MS};

fn sync_frame(s: State, frame: &mut u64, now: u64) -> State {
    *frame += 1;
    let n = *frame;
    let (s, _) = step(s, Event::Made { n, now });
    step(s, Event::Wrote { n, now }).0
}

fn press_at(from: u64, to: u64, toggles: bool, enter: bool) -> Press {
    Press {
        from,
        to,
        toggles,
        enter,
        over: false,
    }
}

fn step_key(s: State, key: Key, came: u64, read: u64) -> (State, Out) {
    step(s, Event::Key { key, came, read })
}

#[test]
fn owner_and_keyboard_agree_on_quiet_second() {
    assert_eq!(QUIET, QUIET_MS);
    let front = Front { nth: 1, turn: 0 };
    let (mut kb, mut st, mut frame) = (Keyboard::default(), idle(), 0);
    kb.shows(front, None, 0);
    (st, _) = step(st, Event::Asks { id: 1, now: 0 });
    st = sync_frame(st, &mut frame, 0);

    assert_eq!(kb.press(press_at(500, 500, false, false)), Goes::Prompt);
    kb.prompt(false, false);
    let (st, out1) = step_key(st, Key::Esc, 500, 500);
    assert_eq!(out1, Out::Prompt);

    let st = sync_frame(st, &mut frame, 1_500);
    assert_eq!(
        kb.press(press_at(1_500, 1_500, false, false)),
        Goes::Box(front)
    );
    let (_, out2) = step_key(st, Key::Char(121), 1_500, 1_500);
    assert_eq!(
        out2,
        Out::Box {
            id: 1,
            key: Key::Char(121),
        }
    );
}

#[test]
fn owner_and_keyboard_agree_on_toggle_and_late_toggle() {
    let front = Front { nth: 1, turn: 0 };
    let (mut kb, mut st, mut frame) = (Keyboard::default(), idle(), 0);
    kb.shows(front, None, 5_000);
    (st, _) = step(st, Event::Asks { id: 1, now: 5_000 });
    st = sync_frame(st, &mut frame, 5_000);

    assert_eq!(kb.press(press_at(4_999, 5_100, true, false)), Goes::Late);
    let (st, o1) = step_key(st, Key::Toggle, 4_999, 5_100);
    assert_eq!(o1, Out::Nothing);

    assert_eq!(kb.press(press_at(5_101, 5_101, false, true)), Goes::Dropped);
    let (st, o2) = step_key(st, Key::Enter, 5_101, 5_101);
    assert_eq!(o2, Out::Nothing);

    assert_eq!(kb.press(press_at(5_500, 5_500, true, false)), Goes::Taken);
    let (st, o3) = step_key(st, Key::Toggle, 5_500, 5_500);
    assert_eq!(o3, Out::Taken);
    let st = sync_frame(st, &mut frame, 5_500);
    assert_eq!(
        kb.press(press_at(5_501, 5_501, false, false)),
        Goes::Box(front)
    );
    let (_, o4) = step_key(st, Key::Char(121), 5_501, 5_501);
    assert_eq!(
        o4,
        Out::Box {
            id: 1,
            key: Key::Char(121),
        }
    );
}

#[test]
fn owner_and_keyboard_agree_on_enter_guard() {
    let front = Front { nth: 1, turn: 0 };
    let (mut kb, mut st, mut frame) = (Keyboard::default(), idle(), 0);
    kb.shows(front, None, 0);
    (st, _) = step(st, Event::Asks { id: 1, now: 0 });
    st = sync_frame(sync_frame(st, &mut frame, 0), &mut frame, 1_000);

    assert_eq!(
        kb.press(press_at(1_000, 1_000, false, true)),
        Goes::Box(front)
    );
    let (st, out) = step_key(st, Key::Enter, 1_000, 1_000);
    assert_eq!(
        out,
        Out::Box {
            id: 1,
            key: Key::Enter,
        }
    );

    kb.clears();
    let (mut st, _) = step(st, Event::Gone { now: 1_000 });
    for at in [1_150, 1_999, 2_298] {
        assert_eq!(kb.press(press_at(at, at, false, true)), Goes::Dropped);
        let (next, o) = step_key(st, Key::Enter, at, at);
        assert_eq!(o, Out::Nothing);
        st = next;
    }
    assert_eq!(kb.press(press_at(2_598, 2_598, false, true)), Goes::Prompt);
    let (_, o) = step_key(st, Key::Enter, 2_598, 2_598);
    assert_eq!(o, Out::Prompt);
}

#[test]
fn step_candidate_work_is_bounded_to_1024_and_pure() {
    assert_eq!(MAX_CANDIDATES, 1_024);
    let items: Vec<usize> = (0..10_000).collect();
    assert_eq!(bounded_candidates(&items).len(), 1_024);
    let mut visited = 0_usize;
    let matched = match_candidates(&items, |&n| {
        visited += 1;
        n % 2 == 0
    });
    assert_eq!(visited, 1_024);
    assert_eq!(matched.len(), 512);
    assert_eq!(bounded_candidates(&items[..10]).len(), 10);
}

#[test]
fn owner_module_entry_points_are_wired_and_pure() {
    let (s, outs) = crate::owner::run(
        crate::owner::idle(),
        [
            crate::owner::Event::Asks { id: 7, now: 10 },
            crate::owner::Event::Made { n: 1, now: 10 },
            crate::owner::Event::Wrote { n: 1, now: 10 },
        ],
    );
    assert_eq!(outs, vec![crate::owner::Out::Nothing; 3]);
    assert_eq!(crate::owner::due(&s), Some(1_010));
    assert!(crate::owner::sound(&s));
    assert!(crate::owner::drawn_inv(&s));

    for src in [include_str!("mod.rs"), include_str!("step.rs")] {
        for forbidden in [
            "std::fs",
            "std::time",
            "std::env",
            "std::net",
            "std::process",
        ] {
            assert!(!src.contains(forbidden), "must stay pure: {forbidden}");
        }
    }
}
