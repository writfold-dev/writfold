//! The editing keys against the prompt's other keys (#917).
use super::*;

fn chord(code: KeyCode, modifiers: KeyModifiers) -> Key {
    Key::Key(KeyEvent::new(code, modifiers))
}

/// Every key of the table reaches the editor, with agent rows shown and the
/// screen full, where `Ctrl+T` and the scrolling keys are live: each one
/// says the draft and nothing else.
#[test]
fn no_key_of_the_table_is_one_of_the_prompts_others() {
    use KeyCode::{Backspace, Char, End, Enter, Home, Left, Right};
    const NONE: KeyModifiers = KeyModifiers::NONE;
    const CTRL: KeyModifiers = KeyModifiers::CONTROL;
    const ALT: KeyModifiers = KeyModifiers::ALT;
    let mut reader = TestReader::default();
    reader.local.rows = true;
    reader.local.full = true;
    typed(&mut reader, "one two");
    let table = [
        (Char('a'), CTRL),
        (Home, NONE),
        (Char('e'), CTRL),
        (End, NONE),
        (Char('b'), CTRL),
        (Left, NONE),
        (Char('f'), CTRL),
        (Right, NONE),
        (Char('b'), ALT),
        (Left, CTRL),
        (Char('f'), ALT),
        (Right, CTRL),
        (Char('w'), CTRL),
        (Backspace, ALT),
        (Char('d'), ALT),
        (Char('u'), CTRL),
        (Char('k'), CTRL),
        (Char('y'), CTRL),
        (Char('d'), CTRL),
        (Enter, ALT),
        (Char('j'), CTRL),
    ];
    for (code, modifiers) in table {
        if reader.draft.text().is_empty() {
            typed(&mut reader, "one two");
        }
        let said = reader.read(chord(code, modifiers));
        assert!(
            matches!(said.as_slice(), [Input::Draft { .. }]),
            "{code:?} {modifiers:?}: {said:?}"
        );
    }
    // The others are not the table's: the draft stands.
    let draft = reader.draft.text().to_owned();
    for (other, said) in [
        (chord(KeyCode::BackTab, KeyModifiers::SHIFT), Input::Mode),
        (ctrl_key('o'), Input::Page(Page::Open)),
    ] {
        assert_eq!(reader.read(other), [said]);
        reader.paging = false;
    }
    assert_eq!(reader.read(ctrl_key('t')), [Input::Pick(PickKey::Jump)]);
    assert_eq!(reader.draft.text(), draft);
}

#[test]
fn a_backslash_and_enter_is_a_new_line_and_enter_alone_sends() {
    let mut reader = TestReader::default();
    typed(&mut reader, "one\\");
    assert_eq!(
        reader.read(key(KeyCode::Enter)),
        [Input::Draft {
            text: "one\n".into(),
            cursor: 4,
            pastes: Default::default(),
        }]
    );
    typed(&mut reader, "two");
    assert!(
        reader
            .read(key(KeyCode::Enter))
            .contains(&Input::Submit("one\ntwo".into()))
    );
}

#[test]
fn ctrl_d_deletes_and_on_an_empty_prompt_leaves() {
    let mut reader = TestReader::default();
    typed(&mut reader, "ab");
    reader.read(ctrl_key('a'));
    assert_eq!(
        reader.read(ctrl_key('d')),
        [Input::Draft {
            text: "b".into(),
            cursor: 0,
            pastes: Default::default(),
        }]
    );
    reader.read(ctrl_key('d'));
    assert_eq!(reader.read(ctrl_key('d')), [Input::Quit]);
}

#[test]
fn mail_accepts_newlines_and_a_hidden_key_stays_one_line() {
    let mut reader = TestReader::default();
    let new_lines = [
        KeyEvent::new(KeyCode::Char('j'), KeyModifiers::CONTROL),
        KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT),
        KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT),
    ];
    reader.mailing = true;
    for new_line in new_lines {
        let got = reader.mail_key(&new_line);
        assert!(
            matches!(got.as_slice(), [Input::MailDraft { text, .. }] if text.ends_with('\n')),
            "{new_line:?}: {got:?}"
        );
    }
    reader.mailing = false;
    reader.local.login = 2;
    reader.read(key(KeyCode::Char('k')));
    assert_eq!(reader.read(ctrl_key('j')), [Input::Masked(1)]);
}

/// What is deleted in the hidden key's field goes with the field: neither
/// the prompt nor a box opened again can put it back.
#[test]
fn a_secret_deleted_in_its_field_cannot_be_put_back() {
    for leave in [key(KeyCode::Esc), ctrl_key('c'), key(KeyCode::Enter)] {
        let mut reader = TestReader::default();
        reader.local.login = 2;
        typed(&mut reader, "sk-test-not-a-key");
        assert_eq!(reader.read(ctrl_key('u')), [Input::Masked(0)]);
        reader.read(leave);
        reader.local.login = 0;
        assert_eq!(
            reader.read(ctrl_key('y')),
            [Input::Draft {
                text: String::new(),
                cursor: 0,
                pastes: Default::default(),
            }]
        );
        reader.local.login = 2;
        assert_eq!(reader.read(ctrl_key('y')), [Input::Masked(0)]);
    }
}

/// `#1803`: `shift+enter` inserts a newline without sending; plain `Enter` sends.
#[test]
fn shift_enter_adds_newline_and_plain_enter_sends() {
    let mut reader = TestReader::default();
    typed(&mut reader, "first");
    let shift_enter = Key::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT));
    assert_eq!(
        reader.read(shift_enter),
        [Input::Draft {
            text: "first\n".into(),
            cursor: 6,
            pastes: Default::default(),
        }]
    );
    typed(&mut reader, "second");
    assert_eq!(
        reader.read(key(KeyCode::Enter)).first(),
        Some(&Input::Submit("first\nsecond".into()))
    );
}

#[test]
fn inline_mouse_wheel_opens_pager_and_full_screen_scrolls() {
    use crossterm::event::MouseEvent;
    let wheel = |kind| {
        Key::Mouse(MouseEvent {
            kind,
            column: 5,
            row: 5,
            modifiers: KeyModifiers::NONE,
        })
    };
    let mut inline = TestReader::default();
    inline.local.rows = true;
    inline.local.full = false;
    assert_eq!(
        inline.read(wheel(MouseEventKind::ScrollUp)),
        vec![Input::Page(Page::Open)]
    );
    assert_eq!(
        inline.read(wheel(MouseEventKind::ScrollUp)),
        vec![Input::Page(Page::Up); crate::full::WHEEL]
    );
    assert_eq!(
        inline.read(wheel(MouseEventKind::ScrollDown)),
        vec![Input::Page(Page::Down); crate::full::WHEEL]
    );
    assert_eq!(
        inline.read(key(KeyCode::Esc)),
        vec![Input::Page(Page::Close)]
    );
    assert!(inline.read(wheel(MouseEventKind::ScrollDown)).is_empty());

    let mut full = TestReader::default();
    full.local.rows = true;
    full.local.full = true;
    assert_eq!(
        full.read(wheel(MouseEventKind::ScrollUp)),
        vec![Input::Scroll(crate::full::Move::Up(crate::full::WHEEL))]
    );
}

#[test]
fn stop_confirm_only_keeps_on_n_and_esc_while_arrows_move_and_close() {
    let mut reader = TestReader::default();
    reader.local.rows = true;
    // Enter list and press `x` to open stop confirmation.
    assert_eq!(
        reader.read(key(KeyCode::Down)),
        vec![Input::Pick(PickKey::Down)]
    );
    assert_eq!(
        reader.read(key(KeyCode::Char('x'))),
        vec![Input::Pick(PickKey::Stop)]
    );
    // Random letters do not dismiss the question as "keep".
    assert!(reader.read(key(KeyCode::Char('z'))).is_empty());
    // Down arrow closes confirmation and emits Down to move focus (#921).
    assert_eq!(
        reader.read(key(KeyCode::Down)),
        vec![Input::Pick(PickKey::Down)]
    );
    // Re-open confirmation: `n` and Esc keep (`Key::Other`).
    assert_eq!(
        reader.read(key(KeyCode::Char('x'))),
        vec![Input::Pick(PickKey::Stop)]
    );
    assert_eq!(
        reader.read(key(KeyCode::Char('n'))),
        vec![Input::Pick(PickKey::Other)]
    );
    assert_eq!(
        reader.read(key(KeyCode::Char('x'))),
        vec![Input::Pick(PickKey::Stop)]
    );
    assert_eq!(
        reader.read(key(KeyCode::Esc)),
        vec![Input::Pick(PickKey::Other)]
    );
}
