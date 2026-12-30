//! Multiline child mail in the edge editor (#1804): newlines, folded pastes,
//! history off, and preserving the main prompt's draft and cursor.
use super::*;
use writfold_harness_view::picker::Key as Pick;

fn alt(code: KeyCode) -> Key {
    Key::Key(KeyEvent::new(code, KeyModifiers::ALT))
}

fn shift(code: KeyCode) -> Key {
    Key::Key(KeyEvent::new(code, KeyModifiers::SHIFT))
}

fn open_mail(reader: &mut TestReader) {
    reader.local.rows = true;
    assert_eq!(
        reader.read(key(KeyCode::Down)),
        vec![Input::Pick(Pick::Down)]
    );
    reader.read(key(KeyCode::Char('m')));
}

#[test]
fn child_mail_takes_all_newline_keys_and_sends_three_lines() {
    let mut reader = TestReader::default();
    open_mail(&mut reader);
    typed(&mut reader, "line one");
    assert_eq!(
        reader.read(alt(KeyCode::Enter)),
        vec![Input::MailDraft {
            text: "line one\n".into(),
            cursor: 9,
            pastes: Default::default(),
        }]
    );
    typed(&mut reader, "line two");
    assert_eq!(
        reader.read(ctrl_key('j')),
        vec![Input::MailDraft {
            text: "line one\nline two\n".into(),
            cursor: 18,
            pastes: Default::default(),
        }]
    );
    typed(&mut reader, "line three");
    assert_eq!(
        reader.read(key(KeyCode::Enter)),
        vec![Input::Pick(Pick::Send)]
    );
    assert_eq!(
        take_mail_sent(&mut reader).as_deref(),
        Some("line one\nline two\nline three")
    );
}

#[test]
fn child_mail_supports_shift_enter_and_backslash_continuation() {
    let mut reader = TestReader::default();
    open_mail(&mut reader);
    typed(&mut reader, "first");
    assert_eq!(
        reader.read(shift(KeyCode::Enter)),
        vec![Input::MailDraft {
            text: "first\n".into(),
            cursor: 6,
            pastes: Default::default(),
        }]
    );
    typed(&mut reader, "second\\");
    assert_eq!(
        reader.read(key(KeyCode::Enter)),
        vec![Input::MailDraft {
            text: "first\nsecond\n".into(),
            cursor: 13,
            pastes: Default::default(),
        }]
    );
    typed(&mut reader, "third");
    assert_eq!(
        reader.read(key(KeyCode::Enter)),
        vec![Input::Pick(Pick::Send)]
    );
    assert_eq!(
        take_mail_sent(&mut reader).as_deref(),
        Some("first\nsecond\nthird")
    );
}

#[test]
fn child_mail_history_is_off_and_arrows_move_across_lines() {
    let mut reader = TestReader::default();
    reader.recall.remember("old main prompt");
    open_mail(&mut reader);
    // Up on an empty mail draft never recalls main prompt history.
    assert_eq!(
        reader.read(key(KeyCode::Up)),
        vec![Input::MailDraft {
            text: String::new(),
            cursor: 0,
            pastes: Default::default(),
        }]
    );
    typed(&mut reader, "top");
    reader.read(alt(KeyCode::Enter));
    typed(&mut reader, "mid");
    reader.read(ctrl_key('j'));
    typed(&mut reader, "bot");
    // Up moves from "bot" (end of line 3) to end of line 2 ("top\nmid").
    let up = reader.read(key(KeyCode::Up));
    assert_eq!(
        up,
        vec![Input::MailDraft {
            text: "top\nmid\nbot".into(),
            cursor: 7,
            pastes: Default::default(),
        }]
    );
    // Down returns to end of line 3.
    let down = reader.read(key(KeyCode::Down));
    assert_eq!(
        down,
        vec![Input::MailDraft {
            text: "top\nmid\nbot".into(),
            cursor: 11,
            pastes: Default::default(),
        }]
    );
    assert_eq!(reader.mail.text(), "top\nmid\nbot");
}

#[test]
fn child_mail_folds_long_pastes_and_handles_tab_esc_backspace() {
    let mut reader = TestReader::default();
    open_mail(&mut reader);
    let long = "row\n".repeat(9);
    let out = reader.read(Key::Paste(long.clone()));
    assert!(
        out.iter()
            .any(|i| matches!(i, Input::File(words::Said::Folded((9, 36))))),
        "long paste folds in mail: {out:?}"
    );
    // Move left onto the folded paste: Esc leaves it without cancelling mail.
    let on = reader.read(key(KeyCode::Left));
    assert!(matches!(
        on.as_slice(),
        [Input::MailDraft { pastes, .. }] if pastes.at == Some(false)
    ));
    let opened = reader.read(key(KeyCode::Tab));
    assert!(matches!(
        opened.as_slice(),
        [Input::MailDraft { pastes, .. }] if pastes.at == Some(true)
    ));
    let folded = reader.read(key(KeyCode::Esc));
    assert!(matches!(
        folded.as_slice(),
        [Input::MailDraft { pastes, .. }] if pastes.at.is_none() && pastes.folded.len() == 1
    ));
    // Step onto the folded paste again: Esc leaves it without cancelling mail.
    let on_again = reader.read(key(KeyCode::Left));
    assert!(matches!(
        on_again.as_slice(),
        [Input::MailDraft { pastes, .. }] if pastes.at == Some(false)
    ));
    let left = reader.read(key(KeyCode::Esc));
    assert!(matches!(
        left.as_slice(),
        [Input::MailDraft { pastes, .. }] if pastes.at.is_none()
    ));
    // Stepping onto the paste again and pressing Backspace removes it.
    reader.read(key(KeyCode::Left));
    let gone = reader.read(key(KeyCode::Backspace));
    assert!(
        gone.iter()
            .any(|i| matches!(i, Input::File(words::Said::Removed(1)))),
        "removed notice emitted: {gone:?}"
    );
    // Esc when not on a paste cancels child mail.
    assert_eq!(
        reader.read(key(KeyCode::Esc)),
        vec![Input::Pick(Pick::Cancel)]
    );
}

#[test]
fn main_draft_and_cursor_survive_mail_cancel_and_send() {
    let mut reader = TestReader::default();
    reader.local.rows = true;
    typed(&mut reader, "draft one");
    reader.read(alt(KeyCode::Enter));
    typed(&mut reader, "draft two");
    // Move cursor to between "draft " and "two" on the second line.
    for _ in 0..3 {
        reader.read(key(KeyCode::Left));
    }
    let saved_cursor = reader.draft.before().len();
    assert_eq!(reader.draft.text(), "draft one\ndraft two");
    assert_eq!(saved_cursor, "draft one\ndraft ".len());

    // Enter via Ctrl+T (opened child) -> m -> type 2 lines -> Esc cancel -> Esc back.
    assert_eq!(reader.read(ctrl_key('t')), vec![Input::Pick(Pick::Jump)]);
    reader.read(key(KeyCode::Char('m')));
    typed(&mut reader, "abort");
    reader.read(alt(KeyCode::Enter));
    typed(&mut reader, "second");
    assert_eq!(
        reader.read(key(KeyCode::Esc)),
        vec![Input::Pick(Pick::Cancel)]
    );
    assert_eq!(reader.read(key(KeyCode::Esc)), vec![Input::Pick(Pick::Esc)]);
    assert_eq!(reader.draft.text(), "draft one\ndraft two");
    assert_eq!(reader.draft.before().len(), saved_cursor);

    // Now send a 2-line message and check the main draft and cursor stay intact.
    reader.read(ctrl_key('t'));
    reader.read(key(KeyCode::Char('m')));
    typed(&mut reader, "keep");
    reader.read(ctrl_key('j'));
    typed(&mut reader, "going");
    assert_eq!(
        reader.read(key(KeyCode::Enter)),
        vec![Input::Pick(Pick::Send)]
    );
    assert_eq!(take_mail_sent(&mut reader).as_deref(), Some("keep\ngoing"));
    assert_eq!(reader.read(key(KeyCode::Esc)), vec![Input::Pick(Pick::Esc)]);
    assert_eq!(reader.draft.text(), "draft one\ndraft two");
    assert_eq!(reader.draft.before().len(), saved_cursor);
    assert_eq!(
        reader.read(key(KeyCode::Char('!'))),
        vec![Input::Draft {
            text: "draft one\ndraft !two".into(),
            cursor: saved_cursor + 1,
            pastes: Default::default(),
        }]
    );
}
