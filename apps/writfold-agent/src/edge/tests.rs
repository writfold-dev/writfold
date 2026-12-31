use super::owner::ScreenOwner;
use super::*;
use std::ops::{Deref, DerefMut};

/// Single-owner test harness combining `Reader`, `Local`, and `ScreenOwner` (#1796).
#[derive(Default)]
pub(super) struct TestReader {
    pub reader: Reader,
    pub local: Local,
    pub owner: ScreenOwner,
    pub now: u64,
}

impl Deref for TestReader {
    type Target = Reader;
    fn deref(&self) -> &Self::Target {
        &self.reader
    }
}

impl DerefMut for TestReader {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.reader
    }
}

impl TestReader {
    pub fn read(&mut self, event: Key) -> Vec<Input> {
        let now = self.now;
        self.reader.take(
            event,
            (now, now, Instant::now()),
            &mut self.local,
            &mut self.owner,
        )
    }

    pub fn read_at(&mut self, event: Key, came_ms: u64, read_ms: u64) -> Vec<Input> {
        self.now = self.now.max(read_ms);
        self.reader.take(
            event,
            (came_ms, read_ms, Instant::now()),
            &mut self.local,
            &mut self.owner,
        )
    }
}

fn key(code: KeyCode) -> Key {
    Key::Key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn ctrl_key(letter: char) -> Key {
    Key::Key(KeyEvent::new(KeyCode::Char(letter), KeyModifiers::CONTROL))
}

fn typed(reader: &mut TestReader, text: &str) {
    for letter in text.chars() {
        reader.read(key(KeyCode::Char(letter)));
    }
}

#[test]
fn ctrl_o_in_a_box_opens_the_pager_for_the_request_and_closes_it() {
    let mut reader = TestReader::default();
    reader.owner.give_box(true);
    assert_eq!(reader.read(ctrl_key('o')), vec![Input::Page(Page::Open)]);
    assert!(reader.read(key(KeyCode::Char('1'))).is_empty());
    assert_eq!(reader.read(ctrl_key('o')), vec![Input::Page(Page::Close)]);
}

#[test]
fn a_full_queue_waits_and_loses_nothing() {
    let queue = Queue::new(2);
    let (to, from) = (queue.clone(), Keys(queue, Arc::default()));
    let writer = std::thread::spawn(move || {
        for n in 0..1_000 {
            let draft = Input::Draft {
                text: n.to_string(),
                cursor: 0,
                pastes: Default::default(),
            };
            if to.send(Class::Lossless, draft).is_err() {
                return false;
            }
        }
        to.send(Class::Lossless, Input::Quit).is_ok()
    });
    let mut seen = 0;
    while let Some(input) = wait(&from, Some(Duration::from_secs(5))) {
        match input {
            Input::Draft { text, .. } => {
                assert_eq!(text, seen.to_string(), "in order");
                seen += 1;
            }
            _ => break,
        }
    }
    assert_eq!(seen, 1_000);
    assert!(writer.join().unwrap_or(false));
}

#[test]
fn nothing_due_and_nothing_typed_is_a_quiet_timeout() {
    let from = Keys(Queue::new(1), Arc::default());
    assert_eq!(wait(&from, Some(Duration::from_millis(1))), None);
}

#[test]
fn typing_edits_the_draft_and_enter_sends_it_once() {
    let mut reader = TestReader::default();
    typed(&mut reader, "fix 界 q");
    let sent = reader.read(key(KeyCode::Enter));
    assert_eq!(
        sent,
        vec![
            Input::Submit("fix 界 q".into()),
            Input::Draft {
                text: String::new(),
                cursor: 0,
                pastes: Default::default(),
            }
        ]
    );
    assert!(
        reader
            .read(key(KeyCode::Enter))
            .iter()
            .all(|input| !matches!(input, Input::Submit(_)))
    );
}

#[test]
fn a_paste_is_one_edit_and_never_a_submission() {
    let mut reader = TestReader::default();
    let got = reader.read(Key::Paste("one\r\ntwo".into()));
    assert_eq!(
        got,
        vec![Input::Draft {
            text: "one\ntwo".into(),
            cursor: 7,
            pastes: Default::default(),
        }]
    );
}

#[test]
fn ctrl_c_clears_a_draft_then_leaves() {
    let mut reader = TestReader::default();
    typed(&mut reader, "abc");
    assert!(
        matches!(&reader.read(ctrl_key('c'))[..], [Input::Draft { text, .. }] if text.is_empty())
    );
    assert_eq!(reader.read(ctrl_key('c')), vec![Input::Arm]);
    assert!(matches!(
        &reader.read(key(KeyCode::Char('a')))[..],
        [Input::Draft { .. }]
    ));
    reader.read(key(KeyCode::Backspace));
    assert_eq!(reader.read(ctrl_key('c')), vec![Input::Arm]);
    assert_eq!(reader.read(ctrl_key('c')), vec![Input::Quit]);
    assert_eq!(reader.read(ctrl_key('d')), vec![Input::Quit]);
    assert_eq!(reader.read(key(KeyCode::Esc)), vec![Input::Interrupt]);
}

#[test]
fn the_pager_takes_the_keys_until_it_closes() {
    let mut reader = TestReader::default();
    typed(&mut reader, "draft");
    assert_eq!(reader.read(ctrl_key('o')), vec![Input::Page(Page::Open)]);
    assert_eq!(
        reader.read(key(KeyCode::Char('j'))),
        vec![Input::Page(Page::Down)]
    );
    assert!(reader.read(key(KeyCode::Char('x'))).is_empty());
    assert_eq!(
        reader.read(key(KeyCode::Char('q'))),
        vec![Input::Page(Page::Close)]
    );
    assert_eq!(
        reader.read(key(KeyCode::Char('!'))),
        vec![Input::Draft {
            text: "draft!".into(),
            cursor: 6,
            pastes: Default::default(),
        }]
    );
}

#[test]
fn down_on_an_empty_prompt_enters_the_picker_only_while_rows_show() {
    use writfold_harness_view::picker::Key as Pick;
    let mut reader = TestReader::default();
    assert!(!matches!(
        reader.read(key(KeyCode::Down))[..],
        [Input::Pick(_)]
    ));
    reader.local.rows = true;
    reader.read(Key::Paste("a\nb".into()));
    reader.read(key(KeyCode::Up));
    assert!(matches!(
        reader.read(key(KeyCode::Down))[..],
        [Input::Draft { .. }]
    ));
    assert_eq!(
        reader.read(key(KeyCode::Down)),
        vec![Input::Pick(Pick::Down)]
    );
    assert_eq!(reader.read(key(KeyCode::Esc)), vec![Input::Pick(Pick::Esc)]);
    assert!(matches!(
        &reader.read(key(KeyCode::Char('c')))[..],
        [Input::Draft { text, .. }] if text == "a\nbc"
    ));
    reader.read(ctrl_key('c'));
    assert_eq!(
        reader.read(key(KeyCode::Down)),
        vec![Input::Pick(Pick::Down)]
    );
    assert_eq!(
        reader.read(key(KeyCode::Char('j'))),
        vec![Input::Pick(Pick::Down)]
    );
    assert_eq!(
        reader.read(key(KeyCode::Char('x'))),
        vec![Input::Pick(Pick::Stop)]
    );
    // Unrelated keys do not answer the stop question (#921); `n` keeps it.
    assert_eq!(reader.read(key(KeyCode::Char('z'))), vec![]);
    assert_eq!(
        reader.read(key(KeyCode::Char('n'))),
        vec![Input::Pick(Pick::Other)]
    );
    assert_eq!(reader.read(key(KeyCode::Char('z'))), vec![]);
    assert_eq!(
        reader.read(key(KeyCode::Enter)),
        vec![Input::Pick(Pick::Enter)]
    );
    assert_eq!(reader.read(key(KeyCode::Up)), vec![Input::Page(Page::Up)]);
    assert_eq!(reader.read(key(KeyCode::Esc)), vec![Input::Pick(Pick::Esc)]);
    assert!(matches!(
        &reader.read(key(KeyCode::Char('a')))[..],
        [Input::Draft { .. }]
    ));
}

#[test]
fn the_reader_leaves_the_picker_when_the_loop_closes_it() {
    use writfold_harness_view::picker::Key as Pick;
    let mut reader = TestReader::default();
    reader.local.rows = true;
    assert_eq!(
        reader.read(key(KeyCode::Down)),
        vec![Input::Pick(Pick::Down)]
    );
    reader.close_picker();
    assert!(matches!(
        &reader.read(key(KeyCode::Char('a')))[..],
        [Input::Draft { .. }]
    ));
}

#[test]
fn m_writes_multiline_mail_and_esc_gives_the_draft_back() {
    use writfold_harness_view::picker::Key as Pick;
    let mut reader = TestReader::default();
    reader.local.rows = true;
    reader.read(Key::Paste("to main".into()));
    assert_eq!(
        reader.read(key(KeyCode::Down)),
        vec![Input::Pick(Pick::Down)]
    );
    let started = reader.read(key(KeyCode::Char('m')));
    assert_eq!(
        started,
        vec![
            Input::MailDraft {
                text: String::new(),
                cursor: 0,
                pastes: Default::default(),
            },
            Input::Pick(Pick::Mail)
        ]
    );
    assert_eq!(
        reader.read(key(KeyCode::Char('x'))),
        vec![Input::MailDraft {
            text: "x".into(),
            cursor: 1,
            pastes: Default::default(),
        }]
    );
    assert_eq!(
        reader.read(Key::Paste("y\nz".into())),
        vec![Input::MailDraft {
            text: "xy\nz".into(),
            cursor: 4,
            pastes: Default::default(),
        }]
    );
    assert_eq!(
        reader.read(key(KeyCode::Enter)),
        vec![Input::Pick(Pick::Send)]
    );
    assert_eq!(take_mail_sent(&mut reader).as_deref(), Some("xy\nz"));
    reader.read(key(KeyCode::Char('m')));
    reader.read(key(KeyCode::Char('q')));
    assert_eq!(
        reader.read(key(KeyCode::Esc)),
        vec![Input::Pick(Pick::Cancel)]
    );
    assert_eq!(reader.read(key(KeyCode::Esc)), vec![Input::Pick(Pick::Esc)]);
    assert!(matches!(
        &reader.read(key(KeyCode::Char('!')))[..],
        [Input::Draft { text, .. }] if text == "to main!"
    ));
    reader.read(key(KeyCode::Down));
    reader.read(key(KeyCode::Char('m')));
    assert!(reader.read(key(KeyCode::Enter)).is_empty());
}

#[test]
fn the_box_takes_the_keys_while_it_is_armed() {
    use writfold_harness_view::{decide::Key as Box, keyboard::Front};
    let mut reader = TestReader::default();
    assert!(matches!(
        &reader.read(key(KeyCode::Char('y')))[..],
        [Input::Draft { .. }]
    ));
    reader.owner.give_box(true);
    assert_eq!(
        reader.read(key(KeyCode::Char('y'))),
        vec![Input::Box(Front::default(), Box::Char('y'))]
    );
    assert_eq!(
        reader.read(key(KeyCode::Char('3'))),
        vec![Input::Box(Front::default(), Box::Digit(3))]
    );
    assert_eq!(
        reader.read(key(KeyCode::Esc)),
        vec![Input::Box(Front::default(), Box::Esc)]
    );
    assert_eq!(
        reader.read(ctrl_key('c')),
        vec![Input::Box(Front::default(), Box::Esc)]
    );
    reader.owner.give_box(true);
    reader.local.typing = true;
    assert_eq!(
        reader.read(key(KeyCode::Char('y'))),
        vec![Input::Box(Front::default(), Box::Char('y'))]
    );
    assert_eq!(
        reader.read(key(KeyCode::Char('3'))),
        vec![Input::Box(Front::default(), Box::Char('3'))]
    );
    reader.owner.give_box(false);
    assert!(matches!(
        &reader.read(key(KeyCode::Char('y')))[..],
        [Input::Draft { .. }]
    ));
}

#[test]
fn an_enter_taken_for_the_box_that_went_is_said_over_a_draft() {
    for (draft, says) in [("half a", true), ("", false)] {
        let mut reader = TestReader::default();
        typed(&mut reader, draft);
        reader.owner.give_box(true);
        let first = reader.read(key(KeyCode::Enter));
        assert!(matches!(first.first(), Some(Input::Box(..))), "{first:?}");
        reader.owner.give_box(false);
        let second = reader.read(key(KeyCode::Enter));
        let said = second.contains(&Input::File(words::Said::Doubled));
        assert_eq!(said, says, "{second:?}");
        assert!(!second.iter().any(|one| matches!(one, Input::Submit(_))));
        assert_eq!(reader.draft.text(), draft);
    }
}

/// Architecture invariant (#1796): no `edge/board.rs`, no mirrored atomics or
/// mutexes in `edge/pick.rs`, `edge/lists.rs`, or `edge/words.rs`, and the
/// owner calls the proved `writfold_harness_view::owner::{step, due}`.
#[test]
fn one_owner_architecture_has_no_board_or_mirrored_locks() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/edge");
    assert!(!dir.join("board.rs").exists(), "edge/board.rs must be gone");
    for (file, src) in [
        ("pick.rs", include_str!("pick.rs")),
        ("lists.rs", include_str!("lists.rs")),
        ("words.rs", include_str!("words.rs")),
    ] {
        for forbidden in [
            "AtomicBool",
            "AtomicU8",
            "AtomicU64",
            "Mutex",
            "thread::sleep",
        ] {
            assert!(!src.contains(forbidden), "{file} must not use {forbidden}");
        }
    }
    let owner_src = include_str!("owner.rs");
    assert!(owner_src.contains("owner::step"));
    assert!(owner_src.contains("owner::due"));
}

mod hints;
mod jump;
mod keys;
mod mail;
mod menu;
mod recall;
mod rewind;
mod stamps;
