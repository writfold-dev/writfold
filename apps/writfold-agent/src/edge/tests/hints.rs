//! Every hint on screen, and every key `/help` names, is one the reader
//! takes in that state.
use super::*;
use writfold_harness_view::list;
use writfold_harness_view::status::{self, Held, Pressed};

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
        Pressed::Menu(which) => key(match which {
            list::Key::Up => KeyCode::Up,
            list::Key::Down => KeyCode::Down,
            list::Key::PageUp => KeyCode::PageUp,
            list::Key::PageDown => KeyCode::PageDown,
            list::Key::Enter => KeyCode::Enter,
        }),
        Pressed::Complete => key(KeyCode::Tab),
        Pressed::Slide => key(KeyCode::Left),
        Pressed::Allow => Key::Key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL)),
        Pressed::Close => key(KeyCode::Esc),
        Pressed::Newline => Key::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT)),
        Pressed::Recall => key(KeyCode::Up),
        Pressed::Remove => key(KeyCode::Backspace),
        Pressed::Page => key(KeyCode::PageUp),
        Pressed::Ends => key(KeyCode::Char('g')),
        Pressed::Turn => key(KeyCode::Right),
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
    match held {
        Held::Decide(_) => reader.shared.set_box(true, false),
        Held::Rewind => reader.shared.set_rewinding(true),
        Held::Pager => reader.shared.paged(),
        Held::Usage => reader.shared.set_screen(true),
        Held::Menu => typed(&mut reader, "/"),
        Held::Slider { .. } => typed(&mut reader, "/effort "),
        Held::Models { .. } => typed(&mut reader, "/model "),
        Held::Editing => reader.recall.remember("sent before"),
        Held::Files { .. } => typed(&mut reader, "@"),
        // Pasted, and the cursor put on it; `open` unfolds it first.
        Held::Paste { open } => {
            reader.read(Key::Paste("line\n".repeat(9)));
            reader.read(key(KeyCode::Left));
            if open {
                reader.read(key(KeyCode::Tab));
            }
        }
        _ => {}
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
        Held::Decide(writfold_harness_view::decide::Deciding::ALL),
        Held::Menu,
        Held::Slider { levels: true },
        Held::Models { levels: true },
        Held::Rewind,
        Held::Files { folder: true },
        Held::Files { folder: false },
        Held::Pager,
        Held::Editing,
        Held::Usage,
        Held::Paste { open: false },
        Held::Paste { open: true },
    ];
    for state in states {
        for hint in [status::hints(state), status::help_only(state)].concat() {
            for what in hint.pressed {
                let inputs = held(state).read(pressed(*what));
                let acted = inputs.iter().any(|input| match input {
                    // A line break and a recalled prompt change the text.
                    Input::Draft { text, .. } => {
                        text.is_empty() || matches!(state, Held::Editing | Held::Paste { .. })
                    }
                    _ => true,
                });
                assert!(
                    acted && !inputs.is_empty(),
                    "{state:?}: {:?} did nothing: {inputs:?}",
                    hint.text()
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
            .all(|hint| hint.text() == "esc esc rewind"),
        "idle, Esc interrupts nothing: it only starts a rewind"
    );
    assert!(
        idle.iter()
            .all(|hint| !hint.pressed.contains(&Pressed::Pick(PickKey::Down)))
    );
}
