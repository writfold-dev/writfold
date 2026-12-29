//! When a key counts as pressed (#551, #1796): stamped `(came_ms, read_ms)`
//! routed through the Lean-proved `ScreenOwner` (`owner::step` / `owner::due`).
use super::*;
use writfold_harness_view::keyboard::Front;

const A: Front = Front { nth: 1, turn: 0 };
const B: Front = Front { nth: 2, turn: 0 };

struct At {
    reader: TestReader,
    wake: ReaderWake,
    last_empty: u64,
}

fn at() -> At {
    At {
        reader: TestReader::default(),
        wake: ReaderWake::new(),
        last_empty: 0,
    }
}

impl At {
    /// Draw a frame showing `front` at `ms` (`Made` then `Wrote`).
    fn draws(&mut self, front: Front, ms: u64) {
        self.reader.owner.sync_front(Some((front, None)), ms);
        let n = self.reader.owner.made(ms, false);
        self.reader.owner.wrote(n, ms, &self.wake);
    }

    /// Key read at `ms`. If `ready`, it lay ready since `last_empty`; else
    /// an empty look happened at `ms`.
    fn press(&mut self, event: Key, ms: u64, ready: bool) -> Vec<Input> {
        let came = if ready { self.last_empty } else { ms };
        if !ready {
            self.last_empty = ms;
        }
        self.reader.read_at(event, came, ms)
    }

    fn reads(&mut self, code: KeyCode, ms: u64, ready: bool) -> Vec<Input> {
        self.press(key(code), ms, ready)
    }
}

fn to(inputs: &[Input]) -> Option<Front> {
    inputs.iter().find_map(|input| match input {
        Input::Box(front, _) => Some(*front),
        _ => None,
    })
}

#[test]
fn a_key_after_ten_idle_seconds_was_pressed_as_it_was_read() {
    let mut at = at();
    at.reads(KeyCode::Up, 10, false);
    at.draws(A, 100);
    // Quiet second elapsed -> frame draws box holding at 1_200.
    at.draws(A, 1_200);
    let inputs = at.reads(KeyCode::Down, 10_000, false);
    assert_eq!(to(&inputs), Some(A));
}

#[test]
fn a_key_that_lay_ready_may_have_been_pressed_before_the_box() {
    let mut at = at();
    at.reads(KeyCode::Up, 10, false);
    at.draws(A, 100);
    at.draws(A, 1_200);
    for ms in [2_000, 2_001] {
        assert_eq!(to(&at.reads(KeyCode::Enter, ms, true)), None);
    }
    // Prompt took keyboard back on stale Enter; a new quiet frame gives it again.
    at.draws(A, 3_500);
    assert_eq!(to(&at.reads(KeyCode::Enter, 4_000, false)), Some(A));
}

#[test]
fn the_first_key_of_a_session_is_no_newer_for_being_the_first() {
    let mut at = at();
    at.draws(A, 100);
    at.draws(A, 1_200);
    assert_eq!(to(&at.reads(KeyCode::Enter, 2_000, true)), None);
}

#[test]
fn a_ctrl_g_from_before_the_box_does_not_give_it_the_keyboard() {
    let mut at = at();
    at.draws(A, 0);
    at.reads(KeyCode::Up, 10, false);
    at.draws(B, 1_000);
    let mut inputs = at.press(ctrl_key('g'), 2_000, true);
    inputs.extend(at.reads(KeyCode::Enter, 2_001, true));
    assert_eq!(to(&inputs), None, "{inputs:?}");
    assert!(inputs.contains(&Input::File(words::Said::Late)));
    assert!(!inputs.iter().any(|input| matches!(input, Input::Submit(_))));
    // Pressed while B stands, ctrl+g takes keyboard on the next frame;
    // Enter answers once past the 300 ms hold from the bounced Enter at 2_001.
    at.press(ctrl_key('g'), 2_100, false);
    at.draws(B, 2_100);
    assert_eq!(to(&at.reads(KeyCode::Enter, 2_400, false)), Some(B));
}

#[test]
fn a_standstill_resets_an_unasked_box_and_keeps_a_ctrl_g_box() {
    let mut at = at();
    at.draws(A, 100);
    at.draws(A, 1_200);
    at.reader.owner.stood(5_000, &at.wake);
    assert_eq!(to(&at.reads(KeyCode::Enter, 5_010, false)), None);
    // Next frame starts a fresh quiet second.
    at.draws(A, 5_100);
    assert_eq!(to(&at.reads(KeyCode::Enter, 6_050, false)), None);
    at.draws(A, 7_200);
    assert_eq!(to(&at.reads(KeyCode::Enter, 7_210, false)), Some(A));

    // A box given by ctrl+g keeps the keyboard across a standstill.
    let mut held = self::at();
    held.draws(A, 100);
    held.press(ctrl_key('g'), 200, false);
    held.draws(A, 200);
    held.reader.owner.stood(5_000, &held.wake);
    assert_eq!(to(&held.reads(KeyCode::Enter, 5_010, false)), Some(A));
}

#[test]
fn a_return_from_lend_or_stop_requires_a_fresh_frame_even_after_ctrl_g() {
    let mut at = at();
    at.draws(A, 100);
    at.press(ctrl_key('g'), 200, false);
    at.draws(A, 200);
    at.reader.owner.back(5_000, &at.wake);
    // Unread key from before return cannot answer; Enter older than return is dropped.
    assert_eq!(to(&at.reads(KeyCode::Char('y'), 5_001, true)), None);
    assert_eq!(to(&at.reads(KeyCode::Enter, 5_002, true)), None);
    // Fresh frame after return restores ctrl+g box.
    at.draws(A, 5_010);
    assert_eq!(to(&at.reads(KeyCode::Char('y'), 5_020, false)), Some(A));
}

#[test]
fn a_key_the_reader_was_too_late_for_is_not_new() {
    for (last, goes) in [(300, None), (1_200, Some(A))] {
        let mut at = at();
        at.draws(A, 100);
        at.draws(A, 1_200);
        at.last_empty = last;
        let read = at.press(key(KeyCode::Enter), 1_800, true);
        assert_eq!(to(&read), goes, "nothing to read at {last}");
    }
}

#[test]
fn a_reader_that_was_not_woken_answers_no_box() {
    for code in [KeyCode::Enter, KeyCode::Char('1')] {
        let mut at = at();
        at.reads(KeyCode::Up, 10, false);
        at.draws(A, 5_000);
        at.draws(A, 6_100);
        assert_eq!(to(&at.press(key(code), 60_000, true)), None, "{code:?}");
    }
    let mut at = at();
    at.draws(A, 5_000);
    let read = at.press(ctrl_key('g'), 60_000, true);
    assert!(read.contains(&Input::File(words::Said::Late)), "{read:?}");
}

#[test]
fn in_flight_key_count_tracks_keys_between_made_and_wrote() {
    let mut at = at();
    at.draws(A, 100);
    let n = at.reader.owner.made(1_200, false);
    assert!(at.reader.owner.draws_holding());
    // Key arrives before `wrote` lands -> counted in Q7 counter and goes to prompt.
    let out = at.reads(KeyCode::Char('a'), 1_201, false);
    assert_eq!(to(&out), None);
    assert_eq!(at.reader.owner.in_flight_keys, 1);
    at.reader.owner.wrote(n, 1_205, &at.wake);
}
