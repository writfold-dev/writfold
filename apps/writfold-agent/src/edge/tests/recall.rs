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

#[test]
fn a_long_paste_is_kept_whole_and_one_that_does_not_fit_is_said() {
    let mut reader = Reader::default();
    let log = "2026-12-25 a line of a log\n".repeat(2000);
    let kept = reader.read(Key::Paste(log.clone()));
    assert_eq!(drafted(&kept), Some(log.clone()));
    let refused = reader.read(Key::Paste("x".repeat(crate::editor::MOST)));
    assert_eq!(drafted(&refused), Some(log), "the draft stands");
    assert!(
        refused
            .iter()
            .any(|input| matches!(input, Input::File(at::Said::TooLong(crate::editor::MOST))))
    );
}

/// The text of a pasted prompt that begins as a command does.
const PASTED: &str = "/quit\none\ntwo\nthree\nfour\nfive\nsix\nseven";

fn enter(reader: &mut Reader) -> Option<Input> {
    let out = reader.read(key(KeyCode::Enter));
    out.into_iter()
        .find(|input| matches!(input, Input::Submit(_) | Input::Prompt(_)))
}

#[test]
fn a_prompt_recalled_or_taken_back_is_still_no_command() {
    let mut reader = Reader::default();
    let prompt = Some(Input::Prompt(PASTED.into()));
    reader.read(crossterm::event::Event::Paste(PASTED.into()));
    assert_eq!(enter(&mut reader), prompt);
    reader.read(key(KeyCode::Up));
    assert_eq!(enter(&mut reader), prompt, "recalled");
    // Taken back, and what was typed after it, as the loop loads them.
    reader.shared.load(format!("{PASTED}\n\nand more"));
    let joined = Some(Input::Prompt(format!("{PASTED}\n\nand more")));
    assert_eq!(enter(&mut reader), joined);
    // A line typed afterwards is read as ever.
    for c in "/quit".chars() {
        reader.read(key(KeyCode::Char(c)));
    }
    assert!(!reader.draft.leads_as_prompt());
}
