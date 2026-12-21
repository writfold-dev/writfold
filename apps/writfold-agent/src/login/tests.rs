use super::*;
use crate::theme::cells;

fn room() -> Room {
    Room {
        width: 60,
        measure: cells,
    }
}

fn text(dialog: &Dialog) -> String {
    dialog
        .rows(room())
        .iter()
        .map(|l| l.text.clone())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_box_chooses_a_method_and_esc_closes_it() {
    let mut dialog = Dialog::new("OpenAI", None);
    assert_eq!(dialog.stage(), 1);
    assert!(text(&dialog).contains("> 1. Sign in with ChatGPT"));
    assert_eq!(dialog.key(Key::Down), Move::Stay);
    assert_eq!(dialog.key(Key::Down), Move::Stay);
    assert_eq!(dialog.key(Key::Down), Move::Stay);
    assert!(text(&dialog).contains("> 3. Use an API key"));
    assert_eq!(dialog.key(Key::Esc), Move::Close);
}

#[test]
fn chatgpt_without_a_client_id_says_why_and_stays() {
    let mut dialog = Dialog::new("OpenAI", Some("set the client ID".into()));
    // The cursor starts on the API key and skips the choices that are off.
    assert!(text(&dialog).contains("> 3. Use an API key"));
    assert_eq!(dialog.key(Key::Up), Move::Stay);
    assert!(text(&dialog).contains("> 3. Use an API key"));
    // Were the cursor on a choice that is off, Enter says why and stays.
    dialog.choice = 0;
    assert_eq!(dialog.key(Key::Enter), Move::Stay);
    assert!(text(&dialog).contains("set the client ID"));
    let mut on = Dialog::new("OpenAI", None);
    assert_eq!(
        on.key(Key::Enter),
        Move::Do(Task::Chatgpt { device: false })
    );
    assert_eq!(on.stage(), 3);
    assert_eq!(on.key(Key::Esc), Move::Do(Task::Cancel));
}

#[test]
fn a_key_is_typed_masked_and_sent_once_and_the_box_never_holds_its_text() {
    let mut dialog = Dialog::new("OpenAI", None);
    dialog.key(Key::Down);
    dialog.key(Key::Down);
    assert_eq!(dialog.key(Key::Enter), Move::Stay);
    assert_eq!(dialog.stage(), 2);
    dialog.masked(4);
    let shown = text(&dialog);
    assert!(
        shown.contains("\u{2022}\u{2022}\u{2022}\u{2022}") && !shown.contains("sk-"),
        "{shown}"
    );
    assert_eq!(dialog.entered(Hidden::new("  ".into())), Move::Stay);
    let sent = dialog.entered(Hidden::new("sk-SECRET".into()));
    assert_eq!(sent, Move::Do(Task::Key(Hidden::new("sk-SECRET".into()))));
    assert!(
        !format!("{sent:?}").contains("SECRET"),
        "Debug must not show the key"
    );
    assert!(!text(&dialog).contains("SECRET"));
}

#[test]
fn the_address_is_shown_whole_and_the_code_with_it() {
    let mut dialog = Dialog::new("OpenAI", None);
    dialog.key(Key::Enter);
    let url = format!(
        "https://auth.example.invalid/authorize?{}",
        "a=b&".repeat(40)
    );
    dialog.progress(&Progress::Url {
        url: url.clone(),
        opened: false,
    });
    let joined: String = text(&dialog).split_whitespace().collect();
    assert!(
        joined.contains(&url.replace(' ', "")),
        "the address must not be cut: {joined}"
    );
    dialog.progress(&Progress::Code {
        url: "https://x.invalid/device".into(),
        code: "ABCD-1234".into(),
    });
    assert!(text(&dialog).contains("ABCD-1234"));
}
