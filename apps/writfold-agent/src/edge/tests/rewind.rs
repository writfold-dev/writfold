//! Esc twice on an empty prompt opens the rewind list; its keys; a prompt
//! the loop puts back in the editor (#454).
use super::*;

fn rewinds(inputs: &[Input]) -> Vec<Rewind> {
    inputs
        .iter()
        .filter_map(|input| match input {
            Input::Rewind(key) => Some(*key),
            _ => None,
        })
        .collect()
}

#[test]
fn the_second_esc_on_an_empty_prompt_opens_the_list_and_any_key_between_cancels_it() {
    let mut reader = Reader::default();
    assert_eq!(reader.read(key(KeyCode::Esc)), vec![Input::Interrupt]);
    assert_eq!(rewinds(&reader.read(key(KeyCode::Esc))), [Rewind::Open]);
    // The next Esc starts over: it interrupts.
    assert_eq!(reader.read(key(KeyCode::Esc)), vec![Input::Interrupt]);
    typed(&mut reader, "a");
    assert_eq!(reader.read(key(KeyCode::Esc)), vec![Input::Interrupt]);
    assert!(
        rewinds(&reader.read(key(KeyCode::Esc))).is_empty(),
        "a draft is not empty"
    );
    reader.read(ctrl_key('c'));
    reader.read(key(KeyCode::Esc));
    reader.read(key(KeyCode::Char('x')));
    assert_eq!(reader.read(key(KeyCode::Esc)), vec![Input::Interrupt]);
}

#[test]
fn while_the_list_is_open_the_arrows_enter_and_esc_are_its_and_text_is_not_typed() {
    let shared = std::sync::Arc::new(super::pick::Shared::default());
    let mut reader = Reader::new(shared.clone());
    shared.set_rewinding(true);
    assert_eq!(
        rewinds(&reader.read(key(KeyCode::Up))),
        [Rewind::Key(writfold_harness_view::list::Key::Up)]
    );
    assert_eq!(
        rewinds(&reader.read(key(KeyCode::Down))),
        [Rewind::Key(writfold_harness_view::list::Key::Down)]
    );
    assert_eq!(
        rewinds(&reader.read(key(KeyCode::Enter))),
        [Rewind::Key(writfold_harness_view::list::Key::Enter)]
    );
    assert_eq!(rewinds(&reader.read(key(KeyCode::Esc))), [Rewind::Close]);
    assert!(reader.read(key(KeyCode::Char('z'))).is_empty());
    shared.set_rewinding(false);
    assert_eq!(reader.read(key(KeyCode::Esc)), vec![Input::Interrupt]);
}

#[test]
fn a_prompt_the_loop_puts_back_is_in_the_editor_before_the_next_key() {
    let shared = std::sync::Arc::new(super::pick::Shared::default());
    let mut reader = Reader::new(shared.clone());
    shared.load("fix the timeout".into());
    let after = reader.read(key(KeyCode::Char('!')));
    assert_eq!(
        after,
        vec![Input::Draft {
            text: "fix the timeout!".into(),
            cursor: "fix the timeout!".len(),
            pastes: Default::default(),
        }]
    );
}
