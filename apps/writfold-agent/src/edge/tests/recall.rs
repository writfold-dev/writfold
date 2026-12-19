//! Up and Down recall the prompts sent before (#454).
use super::*;

fn drafted(inputs: &[Input]) -> Option<String> {
    inputs.iter().rev().find_map(|input| match input {
        Input::Draft { text, .. } => Some(text.clone()),
        _ => None,
    })
}

#[test]
fn up_on_an_empty_prompt_recalls_older_prompts_and_down_comes_back() {
    let mut reader = Reader::default();
    reader.recall.remember("first");
    reader.recall.remember("second");
    assert_eq!(
        drafted(&reader.read(key(KeyCode::Up))).as_deref(),
        Some("second")
    );
    assert_eq!(
        drafted(&reader.read(key(KeyCode::Up))).as_deref(),
        Some("first")
    );
    assert_eq!(
        drafted(&reader.read(key(KeyCode::Down))).as_deref(),
        Some("second")
    );
    assert_eq!(
        drafted(&reader.read(key(KeyCode::Down))).as_deref(),
        Some("")
    );
    // Not browsing any more: Up recalls again from the newest.
    assert_eq!(
        drafted(&reader.read(key(KeyCode::Up))).as_deref(),
        Some("second")
    );
}

#[test]
fn typing_makes_the_recalled_prompt_the_operators_and_a_draft_is_not_replaced() {
    let mut reader = Reader::default();
    reader.recall.remember("old");
    reader.read(key(KeyCode::Up));
    let edited = reader.read(key(KeyCode::Char('!')));
    assert_eq!(drafted(&edited).as_deref(), Some("old!"));
    // A draft with text keeps Up for the editor: nothing is recalled.
    assert!(drafted(&reader.read(key(KeyCode::Up))).is_none_or(|text| text == "old!"));
    let sent = reader.read(key(KeyCode::Enter));
    assert!(sent.contains(&Input::Submit("old!".into())), "{sent:?}");
    assert_eq!(
        drafted(&reader.read(key(KeyCode::Up))).as_deref(),
        Some("old!"),
        "what was sent is kept"
    );
}

#[test]
fn down_that_is_not_walking_the_history_is_still_the_pickers() {
    let shared = std::sync::Arc::new(super::pick::Shared::default());
    let mut reader = Reader::new(shared.clone());
    shared.set_rows(true);
    reader.recall.remember("old");
    assert_eq!(
        reader.read(key(KeyCode::Down)),
        vec![Input::Pick(PickKey::Down)]
    );
}

#[test]
fn a_secret_is_not_recalled() {
    let mut reader = Reader::default();
    typed(&mut reader, "use sk-live-0123456789abcdef");
    reader.read(key(KeyCode::Enter));
    assert!(drafted(&reader.read(key(KeyCode::Up))).is_none_or(|text| text.is_empty()));
}
