use super::*;

fn key(code: KeyCode) -> Key {
    Key::Key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn ctrl_key(letter: char) -> Key {
    Key::Key(KeyEvent::new(KeyCode::Char(letter), KeyModifiers::CONTROL))
}

fn typed(reader: &mut Reader, text: &str) {
    for letter in text.chars() {
        reader.read(key(KeyCode::Char(letter)));
    }
}

#[test]
fn ctrl_o_in_a_box_opens_the_pager_for_the_request_and_closes_it() {
    let mut reader = Reader::default();
    reader.shared.give_box(true);
    assert_eq!(reader.read(ctrl_key('o')), vec![Input::Page(Page::Open)]);
    // The pager has the keys now: a digit is not an answer.
    assert!(reader.read(key(KeyCode::Char('1'))).is_empty());
    assert_eq!(reader.read(ctrl_key('o')), vec![Input::Page(Page::Close)]);
}

#[test]
fn a_full_queue_waits_and_loses_nothing() {
    let queue = Queue::new(2);
    let (to, from) = (queue.clone(), Keys(queue, None, Arc::default()));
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
    let from = Keys(Queue::new(1), None, Arc::default());
    assert_eq!(wait(&from, Some(Duration::from_millis(1))), None);
}

#[test]
fn typing_edits_the_draft_and_enter_sends_it_once() {
    let mut reader = Reader::default();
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
    let mut reader = Reader::default();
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
    let mut reader = Reader::default();
    typed(&mut reader, "abc");
    assert!(
        matches!(&reader.read(ctrl_key('c'))[..], [Input::Draft { text, .. }] if text.is_empty())
    );
    // One Ctrl+C on an empty prompt arms; a second leaves; any other key
    // in between disarms.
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
    let mut reader = Reader::default();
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
    // The draft survived the pager; typing resumes on it.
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
    let shared = std::sync::Arc::new(super::pick::Shared::default());
    let mut reader = Reader::new(shared.clone());
    assert!(!matches!(
        reader.read(key(KeyCode::Down))[..],
        [Input::Pick(_)]
    ));
    shared.set_rows(true);
    // A draft of two rows: Down moves the cursor to the last row, then
    // enters the list, and the draft is kept.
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
    // In the list, letters are the picker's, never the draft's.
    assert_eq!(
        reader.read(key(KeyCode::Char('j'))),
        vec![Input::Pick(Pick::Down)]
    );
    assert_eq!(
        reader.read(key(KeyCode::Char('x'))),
        vec![Input::Pick(Pick::Stop)]
    );
    // After `x` the next key answers: `y` stops, any other keeps.
    assert_eq!(
        reader.read(key(KeyCode::Char('z'))),
        vec![Input::Pick(Pick::Other)]
    );
    assert_eq!(reader.read(key(KeyCode::Char('z'))), vec![]);
    assert_eq!(
        reader.read(key(KeyCode::Enter)),
        vec![Input::Pick(Pick::Enter)]
    );
    // Opened: scrolling is the pager's, Esc goes back to the prompt.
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
    let shared = std::sync::Arc::new(super::pick::Shared::default());
    let mut reader = Reader::new(shared.clone());
    shared.set_rows(true);
    assert_eq!(
        reader.read(key(KeyCode::Down)),
        vec![Input::Pick(Pick::Down)]
    );
    shared.close();
    assert!(matches!(
        &reader.read(key(KeyCode::Char('a')))[..],
        [Input::Draft { .. }]
    ));
}

/// `m` starts one line of mail: the keys are its editor's until Enter or
/// Esc; Esc leaves the draft to main as it was.
#[test]
fn m_writes_one_line_of_mail_and_esc_gives_the_draft_back() {
    use writfold_harness_view::picker::Key as Pick;
    let shared = std::sync::Arc::new(super::pick::Shared::default());
    let mut reader = Reader::new(shared.clone());
    shared.set_rows(true);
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
                cursor: 0
            },
            Input::Pick(Pick::Mail)
        ]
    );
    // Letters that are the picker's elsewhere are text here.
    assert_eq!(
        reader.read(key(KeyCode::Char('x'))),
        vec![Input::MailDraft {
            text: "x".into(),
            cursor: 1
        }]
    );
    assert_eq!(
        reader.read(Key::Paste("y\nz".into())),
        vec![Input::MailDraft {
            text: "xy z".into(),
            cursor: 4
        }]
    );
    assert_eq!(
        reader.read(key(KeyCode::Enter)),
        vec![Input::Pick(Pick::Send)]
    );
    // Back in the list; a second line is dropped with Esc.
    reader.read(key(KeyCode::Char('m')));
    reader.read(key(KeyCode::Char('q')));
    assert_eq!(
        reader.read(key(KeyCode::Esc)),
        vec![Input::Pick(Pick::Cancel)]
    );
    assert_eq!(reader.read(key(KeyCode::Esc)), vec![Input::Pick(Pick::Esc)]);
    // The draft to main is as it was.
    assert!(matches!(
        &reader.read(key(KeyCode::Char('!')))[..],
        [Input::Draft { text, .. }] if text == "to main!"
    ));
    // A blank line is never sent.
    reader.read(key(KeyCode::Down));
    reader.read(key(KeyCode::Char('m')));
    assert!(reader.read(key(KeyCode::Enter)).is_empty());
}

/// While the box has the keys they are the box's: letters answer or move,
/// and on the typed row they are text.
#[test]
fn the_box_takes_the_keys_while_it_is_armed() {
    use writfold_harness_view::{decide::Key as Box, keyboard::Front};
    let shared = Arc::new(Shared::default());
    let mut reader = Reader::new(shared.clone());
    assert!(matches!(
        &reader.read(key(KeyCode::Char('y')))[..],
        [Input::Draft { .. }]
    ));
    shared.give_box(true);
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
    shared.give_box(true);
    shared.set_typing(true);
    assert_eq!(
        reader.read(key(KeyCode::Char('y'))),
        vec![Input::Box(Front::default(), Box::Char('y'))]
    );
    assert_eq!(
        reader.read(key(KeyCode::Char('3'))),
        vec![Input::Box(Front::default(), Box::Char('3'))]
    );
    shared.give_box(false);
    assert!(matches!(
        &reader.read(key(KeyCode::Char('y')))[..],
        [Input::Draft { .. }]
    ));
}

mod hints;
mod jump;
mod keys;
mod menu;
mod recall;
mod rewind;
mod stamps;

/// The count of a command is the reader's, as it read it: a key read before
/// the loop comes to the command is one that followed it.
#[test]
fn a_command_carries_the_keys_counted_when_it_was_read() {
    let mut reader = Reader::default();
    let key = |code| Key::Key(KeyEvent::new(code, KeyModifiers::NONE));
    for c in "/goal x".chars() {
        reader.read(key(KeyCode::Char(c)));
    }
    let shared = Arc::clone(&reader.shared);
    let sent = board::stamped(reader.read(key(KeyCode::Enter)), &shared);
    let at = shared.counted();
    assert_eq!(sent.first(), Some(&Input::Commanded(at)), "{sent:?}");
    let letter = board::stamped(reader.read(key(KeyCode::Char('y'))), &shared);
    assert!(!letter.iter().any(|one| matches!(one, Input::Commanded(_))));
    assert_eq!(shared.counted(), at + 1);
}

/// An Enter pressed twice on a box that is gone: over a draft it is said
/// where it went; with nothing to send there is nothing to say.
#[test]
fn an_enter_taken_for_the_box_that_went_is_said_over_a_draft() {
    for (draft, says) in [("half a", true), ("", false)] {
        let mut reader = Reader::default();
        typed(&mut reader, draft);
        reader.shared.give_box(true);
        let first = reader.read(key(KeyCode::Enter));
        assert!(matches!(first.first(), Some(Input::Box(..))), "{first:?}");
        reader.shared.give_box(false);
        let second = reader.read(key(KeyCode::Enter));
        let said = second.contains(&Input::File(words::Said::Doubled));
        assert_eq!(said, says, "{second:?}");
        assert!(!second.iter().any(|one| matches!(one, Input::Submit(_))));
        assert_eq!(reader.draft.text(), draft);
    }
}
