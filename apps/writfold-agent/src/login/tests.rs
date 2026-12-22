use super::*;
use crate::theme::cells;

fn room() -> Room {
    Room {
        draw: writfold_harness_view::markdown::Draw::Full,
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
    let mut dialog = Dialog::new("OpenAI");
    assert_eq!(dialog.stage(), 1);
    assert!(text(&dialog).contains("❯ 1. Continue with ChatGPT"));
    assert_eq!(dialog.key(Key::List(list::Key::Down)), Move::Stay);
    assert_eq!(dialog.key(Key::List(list::Key::Down)), Move::Stay);
    assert_eq!(dialog.key(Key::List(list::Key::Down)), Move::Stay);
    assert!(text(&dialog).contains("❯ 2. Use an API key"));
    assert_eq!(dialog.key(Key::Esc), Move::Close);
}

#[test]
fn chatgpt_is_the_first_choice_and_needs_nothing_set_up() {
    let mut on = Dialog::new("OpenAI");
    assert_eq!(on.key(Key::List(list::Key::Enter)), Move::Do(Task::Chatgpt));
    assert_eq!(on.stage(), 3);
    assert_eq!(on.key(Key::Esc), Move::Do(Task::Cancel));
}

#[test]
fn a_key_is_typed_masked_and_sent_once_and_the_box_never_holds_its_text() {
    let mut dialog = Dialog::new("OpenAI");
    dialog.key(Key::List(list::Key::Down));
    assert_eq!(dialog.key(Key::List(list::Key::Enter)), Move::Stay);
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
fn the_link_is_on_one_row_the_whole_address_under_it_and_what_is_pasted_is_hidden() {
    let mut dialog = Dialog::new("OpenAI");
    dialog.key(Key::List(list::Key::Enter));
    let url = format!(
        "https://auth.example.invalid/authorize?{}",
        "a=b&".repeat(40)
    );
    dialog.progress(&Progress::Url {
        link: "http://127.0.0.1:1455/Ab_c-123".into(),
        url: url.clone(),
        opened: false,
    });
    let shown = text(&dialog);
    assert!(
        shown
            .lines()
            .any(|row| row.trim() == "http://127.0.0.1:1455/Ab_c-123"),
        "{shown}"
    );
    let joined: String = shown.split_whitespace().collect();
    assert!(
        joined.contains(&url),
        "the address must not be cut: {joined}"
    );
    assert_eq!(dialog.stage(), 2, "an address may be pasted");
    dialog.masked(3);
    assert!(text(&dialog).contains("> \u{2022}\u{2022}\u{2022}"));
    let back = Hidden::new("http://127.0.0.1:1455/auth/callback?code=SECRET".into());
    assert_eq!(dialog.entered(back.clone()), Move::Do(Task::Pasted(back)));
    assert!(!text(&dialog).contains("SECRET"));
    assert_eq!(dialog.key(Key::Esc), Move::Do(Task::Cancel));
}
