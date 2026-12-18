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
fn a_full_queue_waits_and_loses_nothing() {
    let (to, from) = mpsc::sync_channel(2);
    let writer = std::thread::spawn(move || {
        for n in 0..1_000 {
            let draft = Input::Draft {
                text: n.to_string(),
                cursor: 0,
            };
            if to.send(draft).is_err() {
                return false;
            }
        }
        to.send(Input::Quit).is_ok()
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
    let (_to, from) = mpsc::sync_channel::<Input>(1);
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
    assert_eq!(reader.read(ctrl_key('c')), vec![Input::Quit]);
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
    typed(&mut reader, "x");
    assert!(!matches!(
        reader.read(key(KeyCode::Down))[..],
        [Input::Pick(_)]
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
