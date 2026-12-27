//! When a key counts as pressed (#551): only when it was read is known, so
//! one that lay ready may have been pressed ever since the last was read.
use super::*;
use writfold_harness_view::keyboard::Front;

const A: Front = Front { nth: 1, turn: 0 };
const B: Front = Front { nth: 2, turn: 0 };

/// A reader, and when the loop's clock began.
struct At {
    reader: Reader,
    base: Instant,
}

fn at() -> At {
    let reader = Reader::new(Arc::default());
    At {
        reader,
        base: Instant::now(),
    }
}

impl At {
    /// The box is drawn `ms` after the start, by the loop's clock.
    fn draws(&self, front: Front, ms: u64) {
        self.reader.shared.clock(ms);
        self.reader.shared.stands(Some(front), None);
        // The clock's base is now: put it back to the start.
        self.reader
            .shared
            .rebase(ms, self.base + Duration::from_millis(ms));
    }

    /// The loop turns `ms` after the start.
    fn turns(&self, ms: u64) {
        let when = self.base + Duration::from_millis(ms);
        self.reader.shared.rebase(ms, when);
    }

    /// A key read `ms` after the start, which lay ready or not. The loop
    /// turned just before.
    fn reads(&mut self, code: KeyCode, ms: u64, ready: bool) -> Vec<Input> {
        self.turns(ms.saturating_sub(100));
        self.press(key(code), ms, ready)
    }

    fn press(&mut self, event: Key, ms: u64, ready: bool) -> Vec<Input> {
        self.reader.ready = ready;
        self.reader
            .read_at(event, self.base + Duration::from_millis(ms))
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
    let inputs = at.reads(KeyCode::Down, 10_000, false);
    assert_eq!(to(&inputs), Some(A));
}

/// The reader was held up from the last key on: the box came, and stood for
/// a second and more, but the key may have been pressed before.
#[test]
fn a_key_that_lay_ready_may_have_been_pressed_before_the_box() {
    let mut at = at();
    at.reads(KeyCode::Up, 10, false);
    at.draws(A, 100);
    let ready = true;
    for ms in [2_000, 2_001] {
        assert_eq!(to(&at.reads(KeyCode::Enter, ms, ready)), None);
    }
    // One pressed when the reader waits again is seen for what it is.
    assert_eq!(to(&at.reads(KeyCode::Enter, 4_000, false)), Some(A));
}

#[test]
fn the_first_key_of_a_session_is_no_newer_for_being_the_first() {
    let mut at = at();
    at.draws(A, 100);
    assert_eq!(to(&at.reads(KeyCode::Enter, 2_000, true)), None);
}

/// `ctrl+g` and Enter for one box, read when another stands there.
#[test]
fn a_ctrl_g_from_before_the_box_does_not_give_it_the_keyboard() {
    let mut at = at();
    at.draws(A, 0);
    at.reads(KeyCode::Up, 10, false);
    at.draws(B, 1_000);
    at.turns(1_900);
    let mut inputs = at.press(ctrl_key('g'), 2_000, true);
    inputs.extend(at.reads(KeyCode::Enter, 2_001, true));
    assert_eq!(to(&inputs), None, "{inputs:?}");
    // The Enter was pressed for a box: it does not send a draft either.
    assert!(!inputs.iter().any(|input| matches!(input, Input::Submit(_))));
    // Pressed while the box stands, it does.
    at.press(ctrl_key('g'), 2_100, false);
    assert_eq!(to(&at.reads(KeyCode::Enter, 2_101, true)), Some(B));
}

/// The process was stopped, or got no processor, while the reader waited: the
/// key was pressed at some time of it, and nobody saw the box for its second.
#[test]
fn a_key_after_the_program_stood_still_does_not_answer_the_box() {
    for code in [Some(KeyCode::Enter), Some(KeyCode::Char('1')), None] {
        let mut at = at();
        at.reads(KeyCode::Up, 10, false);
        at.draws(A, 2_000);
        // Ten seconds with no turn of the loop, and the reader is first.
        let event = code.map_or_else(|| ctrl_key('g'), key);
        let mut inputs = at.press(event, 12_000, false);
        inputs.extend(at.press(key(KeyCode::Enter), 12_001, false));
        assert_eq!(to(&inputs), None, "{code:?}: {inputs:?}");
        // The next frame shows the box: its second begins with it.
        at.draws(A, 12_100);
        assert_eq!(to(&at.reads(KeyCode::Enter, 13_099, false)), None);
        // A letter went to the prompt: then only `ctrl+g` gives it.
        let own = (code != Some(KeyCode::Char('1'))).then_some(A);
        assert_eq!(to(&at.reads(KeyCode::Enter, 14_200, false)), own);
    }
}

/// The loop is first, and turns before it has painted or the key is read.
#[test]
fn a_turn_after_the_program_stood_still_does_not_make_the_box_seen() {
    let mut at = at();
    at.draws(A, 2_000);
    // The pause was ten seconds by the clock: `clock` sees it, and asks for
    // a frame.
    let shared = at.reader.shared.clone();
    let long_ago = Instant::now().checked_sub(Duration::from_secs(10));
    shared.rebase(2_000, long_ago.unwrap_or(at.base));
    assert!(shared.clock(12_000), "a frame is asked for");
    at.turns(12_000);
    assert_eq!(to(&at.press(key(KeyCode::Enter), 12_001, false)), None);
}

/// A box that `ctrl+g` gave the keyboard before keeps it: it was seen.
#[test]
fn a_box_that_was_given_the_keyboard_keeps_it_through_a_pause() {
    let mut at = at();
    at.draws(A, 100);
    at.press(ctrl_key('g'), 300, false);
    let inputs = at.press(key(KeyCode::Enter), 10_000, false);
    assert_eq!(to(&inputs), Some(A));
}

/// A frame that took long to draw is no pause: the box in it was drawn at its
/// end, and has its second from there.
#[test]
fn a_slow_frame_does_not_make_its_own_box_unseen() {
    let at = at();
    let shared = at.reader.shared.clone();
    let begun = Instant::now().checked_sub(Duration::from_secs(2));
    shared.rebase(2_000, begun.unwrap_or(at.base));
    shared.stands(Some(A), None);
    assert!(!shared.clock(4_000), "no other frame is asked for");
    assert!(shared.soon(), "its second runs");
}
