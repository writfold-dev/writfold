//! The skills of a prompt over its keys (#1669): what is marked is what goes.
use super::*;
use crossterm::event::Event as Terminal;
use writfold_harness_view::declared::Def;

fn reader() -> Reader {
    let reader = Reader::default();
    let skills = ["broken", "notes", "review", "review-security"].map(|id| Def {
        id: id.to_owned(),
        off: (id == "broken").then(|| "it does not read".to_owned()),
        ..Def::default()
    });
    reader.shared.skills.tell(Declared {
        skills: skills.into(),
        agents: Vec::new(),
    });
    reader
}

fn key(reader: &mut Reader, code: KeyCode) -> Vec<Input> {
    reader.read(Terminal::Key(KeyEvent::new(code, KeyModifiers::NONE)))
}

fn typed(reader: &mut Reader, text: &str) {
    for c in text.chars() {
        key(reader, KeyCode::Char(c));
    }
}

fn paste(reader: &mut Reader, text: &str) {
    reader.read(Terminal::Paste(text.to_owned()));
}

/// The words marked in the prompt as it stands.
fn marked(reader: &Reader) -> Vec<String> {
    let text = reader.draft.text();
    (reader.naming.marked.iter())
        .map(|&(from, to)| text.get(from..to).unwrap_or("no place").to_owned())
        .collect()
}

/// Enter: the skills that go, the prompt, and what is marked in it.
fn sent(reader: &mut Reader) -> (Vec<String>, String, Vec<String>) {
    let out = key(reader, KeyCode::Enter);
    let mut went = (Vec::new(), String::new(), Vec::new());
    let mut ranges = Vec::new();
    for input in out {
        match input {
            Input::File(Said::Brought { skills, places, .. }) => {
                (went.0, ranges) = (skills, places)
            }
            Input::Prompt(text) | Input::Submit(text) => went.1 = text,
            _ => {}
        }
    }
    went.2 = (ranges.iter())
        .map(|&(from, to)| went.1.get(from..to).unwrap_or("no place").to_owned())
        .collect();
    went
}

fn listing(reader: &Reader) -> Option<String> {
    let known = reader.shared.skills.known();
    match reader.naming.list.as_ref()?.pick(&known)? {
        Pick::Row(id) => Some(id),
        Pick::Off(_) => None,
    }
}

#[test]
fn a_row_goes_in_where_the_word_stood_and_the_rest_stays() {
    let mut r = reader();
    typed(&mut r, "look first\nthen /re");
    assert_eq!(listing(&r).as_deref(), Some("review"));
    assert_eq!(marked(&r), Vec::<String>::new());
    key(&mut r, KeyCode::Tab);
    typed(&mut r, "it, and  /");
    assert_eq!(listing(&r).as_deref(), Some("notes"));
    key(&mut r, KeyCode::Down);
    key(&mut r, KeyCode::Up);
    key(&mut r, KeyCode::Enter);
    assert_eq!(r.draft.text(), "look first\nthen /review it, and  /notes ");
    assert_eq!(marked(&r), ["/review", "/notes"]);
    let (skills, text, places) = sent(&mut r);
    assert_eq!(skills, ["review", "notes"]);
    assert_eq!(text, "look first\nthen /review it, and  /notes");
    assert_eq!(places, ["/review", "/notes"]);
    assert_eq!(marked(&r), Vec::<String>::new());
}

#[test]
fn a_name_typed_whole_is_sent_by_enter_and_a_command_keeps_its_place() {
    let mut r = reader();
    typed(&mut r, "do /review");
    assert_eq!(marked(&r), ["/review"]);
    assert_eq!(sent(&mut r).0, ["review"]);
    // At the start: the line is a prompt, not an unknown command.
    typed(&mut r, "/review it");
    assert!(r.prompts());
    let out = key(&mut r, KeyCode::Enter);
    assert!(
        out.contains(&Input::Prompt("/review it".to_owned())),
        "{out:?}"
    );
    typed(&mut r, "/model");
    assert_eq!(marked(&r), ["/model"]);
    assert_eq!(listing(&r), None);
    let out = key(&mut r, KeyCode::Enter);
    assert!(matches!(out.first(), Some(Input::Menu(_))), "{out:?}");
    // In the middle it is text, and Enter sends it.
    typed(&mut r, "is /model");
    assert_eq!(marked(&r), Vec::<String>::new());
    assert_eq!(sent(&mut r), (vec![], "is /model".to_owned(), vec![]));
}

#[test]
fn what_no_key_typed_is_text_and_esc_closes_the_list_alone() {
    let mut r = reader();
    paste(&mut r, "see /review");
    assert_eq!((marked(&r), listing(&r)), (vec![], None));
    typed(&mut r, " and /notes");
    assert_eq!(marked(&r), ["/notes"]);
    assert_eq!(sent(&mut r).0, ["notes"]);
    // A long paste folds, and a word may stand straight after it.
    paste(&mut r, &"/review\n".repeat(9));
    typed(&mut r, "/rev");
    assert_eq!(listing(&r).as_deref(), Some("review"));
    key(&mut r, KeyCode::Tab);
    assert_eq!(sent(&mut r).0, ["review"]);
    typed(&mut r, "the /rev");
    assert_eq!(
        key(&mut r, KeyCode::Esc).last(),
        Some(&said(Said::Skills(None)))
    );
    assert_eq!(listing(&r), None);
    key(&mut r, KeyCode::Left);
    assert_eq!(listing(&r), None, "a move opens nothing");
    key(&mut r, KeyCode::Right);
    typed(&mut r, "i");
    assert_eq!(listing(&r).as_deref(), Some("review"), "a letter does");
    key(&mut r, KeyCode::Esc);
    typed(&mut r, "ew");
    assert_eq!(marked(&r), ["/review"]);
    key(&mut r, KeyCode::Esc);
    assert_eq!(marked(&r), ["/review"], "Esc changes nothing that acts");
    assert_eq!(sent(&mut r).0, ["review"]);
}

/// Enter takes the row in focus, as in the list of files, and sends only
/// when the word names that row.
#[test]
fn enter_takes_the_row_moved_to_over_a_name_typed_whole() {
    let mut r = reader();
    typed(&mut r, "do /review");
    assert_eq!(marked(&r), ["/review"]);
    key(&mut r, KeyCode::Down);
    assert_eq!(listing(&r).as_deref(), Some("review-security"));
    key(&mut r, KeyCode::Enter);
    assert_eq!(r.draft.text(), "do /review-security ");
    assert_eq!(sent(&mut r).0, ["review-security"]);
    // A row moved to is forgotten with the next letter.
    typed(&mut r, "do /re");
    key(&mut r, KeyCode::Down);
    assert_eq!(listing(&r).as_deref(), Some("review-security"));
    typed(&mut r, "v");
    assert_eq!(listing(&r).as_deref(), Some("review"));
}

#[test]
fn enter_on_a_skill_that_cannot_be_loaded_sends_nothing_and_says_why() {
    let mut r = reader();
    for name in ["do /brok", "do /broken"] {
        typed(&mut r, name);
        assert_eq!(
            key(&mut r, KeyCode::Enter),
            [said(Said::Off("it does not read".to_owned()))]
        );
        assert_eq!(r.draft.text(), name);
        key(&mut r, KeyCode::Esc);
        assert_eq!(sent(&mut r), (vec![], name.to_owned(), vec![]));
    }
}

#[test]
fn moving_opens_no_list_and_the_command_lists_row_names_a_skill() {
    let mut r = reader();
    typed(&mut r, "do /review now");
    for _ in 0..4 {
        key(&mut r, KeyCode::Left);
    }
    assert_eq!(listing(&r), None);
    key(&mut r, KeyCode::Backspace);
    assert_eq!(listing(&r).as_deref(), Some("review"));
    assert_eq!(marked(&r), Vec::<String>::new());
    key(&mut r, KeyCode::Tab);
    assert_eq!(r.draft.text(), "do /review now");
    assert_eq!(sent(&mut r).0, ["review"]);
    r.shared.load("/review ".to_owned());
    typed(&mut r, "it");
    assert_eq!(marked(&r), ["/review"]);
    assert_eq!(sent(&mut r).0, ["review"]);
    // A prompt that comes back is text, as its files are.
    r.shared.load("/review it".to_owned());
    typed(&mut r, "!");
    assert_eq!(marked(&r), Vec::<String>::new());
}

/// The row was taken by a key, so it acts, also where a paste made a part of
/// the word it replaced. What was pasted beside it stays text.
#[test]
fn a_row_taken_over_a_pasted_part_acts() {
    for (typing, pasted) in [("do /", "review"), ("do /re", "view"), ("do /re", "v")] {
        let mut r = reader();
        typed(&mut r, typing);
        paste(&mut r, pasted);
        assert_eq!(marked(&r), Vec::<String>::new());
        key(&mut r, KeyCode::Enter);
        assert_eq!(r.draft.text(), "do /review ");
        assert_eq!(marked(&r), ["/review"], "{typing} {pasted}");
        assert_eq!(sent(&mut r).0, ["review"]);
    }
    let mut r = reader();
    paste(&mut r, "see /notes ");
    typed(&mut r, "/");
    paste(&mut r, "rev");
    key(&mut r, KeyCode::Tab);
    paste(&mut r, "/notes");
    assert_eq!(r.draft.text(), "see /notes /review /notes");
    assert_eq!(marked(&r), ["/review"]);
}
