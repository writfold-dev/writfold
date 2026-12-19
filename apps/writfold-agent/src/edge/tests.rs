use super::*;
use writfold_harness_view::status::{self, Held, Pressed};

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
    reader.shared.set_box(true, false);
    assert_eq!(reader.read(ctrl_key('o')), vec![Input::Page(Page::Open)]);
    // The pager has the keys now: a digit is not an answer.
    assert!(reader.read(key(KeyCode::Char('1'))).is_empty());
    assert_eq!(reader.read(ctrl_key('o')), vec![Input::Page(Page::Close)]);
}

#[test]
fn a_full_queue_waits_and_loses_nothing() {
    let queue = Queue::new(2);
    let (to, from) = (queue.clone(), Keys(queue));
    let writer = std::thread::spawn(move || {
        for n in 0..1_000 {
            let draft = Input::Draft {
                text: n.to_string(),
                cursor: 0,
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
    let from = Keys(Queue::new(1));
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
                cursor: 0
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
            cursor: 7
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
            cursor: 6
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
fn ctrl_t_opens_a_child_from_the_prompt_only_while_rows_are_shown() {
    use writfold_harness_view::picker::Key as Pick;
    let shared = std::sync::Arc::new(super::pick::Shared::default());
    let mut reader = Reader::new(shared.clone());
    // No rows: Ctrl+T is an ordinary key for the editor.
    assert!(matches!(
        &reader.read(ctrl_key('t'))[..],
        [Input::Draft { .. }]
    ));
    shared.set_rows(true);
    assert_eq!(reader.read(ctrl_key('t')), vec![Input::Pick(Pick::Jump)]);
    assert_eq!(reader.read(ctrl_key('t')), vec![Input::Pick(Pick::Jump)]);
    assert_eq!(reader.read(key(KeyCode::Esc)), vec![Input::Pick(Pick::Esc)]);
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

/// The key a hint names, as the terminal sends it.
fn pressed(what: Pressed) -> Key {
    match what {
        Pressed::Interrupt => key(KeyCode::Esc),
        Pressed::Mode => key(KeyCode::BackTab),
        Pressed::Output => ctrl_key('o'),
        Pressed::Clear => ctrl_key('c'),
        Pressed::Scroll => key(KeyCode::Up),
        Pressed::Pick(PickKey::Up) => key(KeyCode::Up),
        Pressed::Pick(PickKey::Down) => key(KeyCode::Down),
        Pressed::Pick(PickKey::Enter) => key(KeyCode::Enter),
        Pressed::Pick(PickKey::Esc) => key(KeyCode::Esc),
        Pressed::Pick(PickKey::Tab) => key(KeyCode::Tab),
        Pressed::Pick(PickKey::Jump) => ctrl_key('t'),
        Pressed::Pick(PickKey::Stop) => key(KeyCode::Char('x')),
        Pressed::Confirm => key(KeyCode::Char('y')),
        Pressed::Decline => key(KeyCode::Char('n')),
        Pressed::Pick(PickKey::Mail) => key(KeyCode::Char('m')),
        Pressed::Pick(PickKey::Send) => key(KeyCode::Enter),
        Pressed::Pick(PickKey::Cancel) => key(KeyCode::Esc),
        Pressed::Choose => key(KeyCode::Down),
        Pressed::Pick(_) => key(KeyCode::Null),
    }
}

/// A reader put in the state `held` describes.
fn held(held: Held) -> Reader {
    let shared = Arc::new(Shared::default());
    shared.set_rows(true);
    let mut reader = Reader::new(shared);
    if matches!(held, Held::List | Held::Open | Held::Confirm | Held::Mail) {
        reader.read(key(KeyCode::Down));
    }
    if held == Held::Decide {
        reader.shared.set_box(true, false);
    }
    if held == Held::Open {
        reader.read(key(KeyCode::Enter));
    }
    if held == Held::Confirm {
        reader.read(key(KeyCode::Char('x')));
    }
    if held == Held::Mail {
        reader.read(key(KeyCode::Char('m')));
        // A line is under way: Enter sends only a line that has words.
        reader.read(key(KeyCode::Char('h')));
    }
    reader
}

/// Every hint the status box shows names a key the state it is shown in
/// takes: pressing it does something other than type a letter.
#[test]
fn every_hint_names_a_key_that_acts_in_its_state() {
    let states = [
        Held::Prompt {
            working: true,
            rows: true,
        },
        Held::Prompt {
            working: false,
            rows: false,
        },
        Held::List,
        Held::Open,
        Held::Confirm,
        Held::Mail,
        Held::Decide,
    ];
    for state in states {
        for hint in status::hints(state) {
            for what in hint.pressed {
                let inputs = held(state).read(pressed(*what));
                let acted = inputs.iter().any(|input| match input {
                    Input::Draft { text, .. } => text.is_empty(),
                    _ => true,
                });
                assert!(
                    acted && !inputs.is_empty(),
                    "{state:?}: {:?} did nothing: {inputs:?}",
                    hint.text
                );
            }
        }
    }
}

/// And the keys the hints leave out do not appear for the wrong state:
/// an idle prompt offers no interrupt, though Esc is still read.
#[test]
fn a_hint_is_shown_only_for_keys_that_do_something_now() {
    let idle = status::hints(Held::Prompt {
        working: false,
        rows: false,
    });
    assert!(
        (idle.iter())
            .filter(|hint| hint.pressed.contains(&Pressed::Interrupt))
            .all(|hint| hint.text == "esc esc rewind"),
        "idle, Esc interrupts nothing: it only starts a rewind"
    );
    assert!(
        idle.iter()
            .all(|hint| !hint.pressed.contains(&Pressed::Pick(PickKey::Down)))
    );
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
    use writfold_harness_view::decide::Key as Box;
    let shared = Arc::new(Shared::default());
    let mut reader = Reader::new(shared.clone());
    assert!(matches!(
        &reader.read(key(KeyCode::Char('y')))[..],
        [Input::Draft { .. }]
    ));
    shared.set_box(true, false);
    assert_eq!(
        reader.read(key(KeyCode::Char('y'))),
        vec![Input::Box(Box::Yes)]
    );
    assert_eq!(
        reader.read(key(KeyCode::Char('3'))),
        vec![Input::Box(Box::Digit(3))]
    );
    assert_eq!(reader.read(key(KeyCode::Esc)), vec![Input::Box(Box::Esc)]);
    assert_eq!(reader.read(ctrl_key('c')), vec![Input::Box(Box::Esc)]);
    shared.set_box(true, true);
    assert_eq!(
        reader.read(key(KeyCode::Char('y'))),
        vec![Input::Box(Box::Char('y'))]
    );
    assert_eq!(
        reader.read(key(KeyCode::Char('3'))),
        vec![Input::Box(Box::Char('3'))]
    );
    shared.set_box(false, false);
    assert!(matches!(
        &reader.read(key(KeyCode::Char('y')))[..],
        [Input::Draft { .. }]
    ));
}

mod menu;
mod recall;
mod rewind;
