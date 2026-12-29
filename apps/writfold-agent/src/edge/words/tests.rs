//! Unified tests for `/` skills and `@` files over one edge module
//! (#1669, #1686, #1687): picks with spaces, kill/yank preserving picks,
//! Esc closing the list without changing what acts, folded pastes, and
//! `words::focus` / `words::enter` wiring.
use super::*;
use crossterm::event::Event as Terminal;
use std::collections::BTreeSet;
use std::sync::Arc;
use writfold_harness_view::declared::{Declared, Def};
use writfold_harness_view::paths::{Files, Found};

const FILES: [&str; 3] = ["README.md", "src/net/retry.rs", "src/lru.rs"];

fn reader(complete: bool) -> Reader {
    let reader = Reader::default();
    let files: BTreeSet<String> = FILES.map(str::to_owned).into();
    reader.shared.at.walked(Arc::new(files), complete);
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

fn ctrl_key(reader: &mut Reader, c: char) -> Vec<Input> {
    reader.read(Terminal::Key(KeyEvent::new(
        KeyCode::Char(c),
        KeyModifiers::CONTROL,
    )))
}

fn typed(reader: &mut Reader, text: &str) -> Vec<Input> {
    text.chars()
        .flat_map(|c| key(reader, KeyCode::Char(c)))
        .collect()
}

fn paste(reader: &mut Reader, text: &str) -> Vec<Input> {
    reader.read(Terminal::Paste(text.to_owned()))
}

fn brought(out: &[Input]) -> (Vec<String>, Vec<String>) {
    out.iter()
        .find_map(|input| match input {
            Input::File(Said::Brought {
                paths, unlooked, ..
            }) => Some((paths.clone(), unlooked.clone())),
            _ => None,
        })
        .unwrap_or_default()
}

fn send(reader: &mut Reader) -> Vec<Input> {
    let mut out = key(reader, KeyCode::Enter);
    if reader.waits_for_pick() {
        out.extend(reader.answered(None));
    }
    out
}

fn marked(reader: &Reader) -> Vec<String> {
    let text = reader.draft.text();
    (reader.words.marked_acts.iter())
        .map(|&(from, to)| text.get(from..to).unwrap_or("no place").to_owned())
        .collect()
}

fn sent_skills(reader: &mut Reader) -> (Vec<String>, String, Vec<String>) {
    let out = key(reader, KeyCode::Enter);
    let mut went = (Vec::new(), String::new(), Vec::new());
    let mut ranges = Vec::new();
    for input in out {
        match input {
            Input::File(Said::Brought { skills, places, .. }) => {
                (went.0, ranges) = (skills, places);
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
    match reader.words.skills.as_ref()?.pick(&known)? {
        Pick::Row(id) => Some(id),
        Pick::Off(_) => None,
    }
}

#[test]
fn a_typed_name_brings_its_file_and_pasted_or_folded_at_does_not() {
    let mut r = reader(true);
    typed(&mut r, "see @README.md now");
    assert_eq!(brought(&send(&mut r)).0, ["README.md"]);
    typed(&mut r, "@src/net/retry.rs");
    assert_eq!(brought(&send(&mut r)).0, ["src/net/retry.rs"]);
    // Pasted text and folded paste bring in nothing.
    paste(&mut r, "see @README.md");
    typed(&mut r, " ");
    assert_eq!(brought(&send(&mut r)).0, Vec::<String>::new());
    paste(&mut r, &"@README.md\n".repeat(9));
    typed(&mut r, " ");
    assert_eq!(brought(&send(&mut r)).0, Vec::<String>::new());
    paste(&mut r, "@READ");
    typed(&mut r, "ME.md ");
    assert_eq!(brought(&send(&mut r)).0, Vec::<String>::new());
    // Esc closes the list until the word changes, and changes nothing that acts (#1686).
    typed(&mut r, "@README.md");
    key(&mut r, KeyCode::Esc);
    assert_eq!(r.words.said, None);
    typed(&mut r, " ");
    assert_eq!(brought(&send(&mut r)).0, ["README.md"]);
    // A pasted word with a key in it: a row taken makes it a path.
    paste(&mut r, "@README.m");
    typed(&mut r, "d");
    key(&mut r, KeyCode::Tab);
    r.answered(Some("README.md".to_owned()));
    assert_eq!(brought(&send(&mut r)).0, ["README.md"]);
}

/// A picked path with spaces is marked as one word and brought whole;
/// kill (Ctrl+K) and yank (Ctrl+Y) preserve the pick over "not typed",
/// and pasting before it shifts its range with the bytes (#1686).
#[test]
fn a_picked_path_with_spaces_survives_paste_kill_and_yank() {
    let mut r = reader(true);
    typed(&mut r, "see @doc");
    key(&mut r, KeyCode::Enter);
    r.answered(Some("docs/my file (v2).md".to_owned()));
    assert_eq!(r.draft.text(), "see @docs/my file (v2).md ");
    assert_eq!(marked(&r), ["@docs/my file (v2).md"]);
    // Move to start and paste prefix: range shifts with bytes.
    ctrl_key(&mut r, 'a');
    paste(&mut r, "hi ");
    assert_eq!(marked(&r), ["@docs/my file (v2).md"]);
    // Kill the whole line and yank it back: pick wins over "not typed".
    ctrl_key(&mut r, 'a');
    ctrl_key(&mut r, 'k');
    assert_eq!(marked(&r), Vec::<String>::new());
    ctrl_key(&mut r, 'y');
    assert_eq!(marked(&r), ["@docs/my file (v2).md"]);
    assert_eq!(brought(&send(&mut r)).0, ["docs/my file (v2).md"]);
}

#[test]
fn a_name_the_walk_has_not_reached_is_looked_up_and_no_key_waits() {
    let mut r = reader(false);
    let out = typed(&mut r, "@new.rs ");
    assert!(out.contains(&emit(Said::LookUp("new.rs".to_owned()))));
    assert!(!r.waits_for_pick());
    let out = send(&mut r);
    assert_eq!(brought(&out), (Vec::new(), vec!["new.rs".to_owned()]));
    typed(&mut r, "@new.rs ");
    r.shared
        .at
        .looked("new.rs".to_owned(), vec!["new.rs".to_owned()]);
    typed(&mut r, "please");
    assert_eq!(
        brought(&send(&mut r)),
        (vec!["new.rs".to_owned()], Vec::new())
    );
}

#[test]
fn a_pick_puts_its_path_where_the_word_stood_and_later_keys_after_it() {
    let mut r = reader(true);
    typed(&mut r, "a @ret");
    let out = key(&mut r, KeyCode::Enter);
    let word = Word {
        at: 2,
        letters: "ret".to_owned(),
    };
    assert_eq!(out, [emit(Said::Take(word, 1))]);
    assert!(r.waits_for_pick());
    r.answered(Some("src/net/retry.rs".to_owned()));
    typed(&mut r, "why");
    assert_eq!(r.draft.text(), "a @src/net/retry.rs why");
    assert_eq!(r.draft.paths(), ["src/net/retry.rs"]);
    for _ in 0..6 {
        key(&mut r, KeyCode::Left);
    }
    typed(&mut r, "x");
    assert_eq!(r.draft.paths(), Vec::<String>::new());
}

#[test]
fn a_ninth_path_is_refused() {
    let mut r = reader(true);
    for _ in 0..paths::MOST {
        typed(&mut r, "@README.md ");
    }
    typed(&mut r, "@READ");
    assert!(key(&mut r, KeyCode::Tab).contains(&emit(Said::Full)));
    assert_eq!(r.draft.paths().len(), paths::MOST);
    assert_eq!(paths::MOST, writfold_core::native::batch::MAX_CALLS);
}

#[test]
fn tab_goes_into_a_folder_and_only_enter_or_a_space_picks_it() {
    let folder = |r: &mut Reader| {
        let files: BTreeSet<String> = ["src/", "src/net/", "src/net/retry.rs"]
            .map(str::to_owned)
            .into();
        r.shared.at.walked(Arc::new(files), true);
    };
    let mut r = Reader::default();
    folder(&mut r);
    typed(&mut r, "@net");
    key(&mut r, KeyCode::Tab);
    r.answered(Some("src/net/".to_owned()));
    assert_eq!(r.draft.text(), "@src/net/");
    assert_eq!(r.draft.paths(), Vec::<String>::new());
    typed(&mut r, " ");
    assert_eq!(r.draft.paths(), ["src/net/"]);
    let mut r = Reader::default();
    folder(&mut r);
    typed(&mut r, "@net");
    key(&mut r, KeyCode::Enter);
    r.answered(Some("src/net/".to_owned()));
    assert_eq!(r.draft.text(), "@src/net/ ");
    assert_eq!(r.draft.paths(), ["src/net/"]);
}

#[test]
fn enter_while_the_tree_is_walked_sends_nothing() {
    let mut r = reader(true);
    typed(&mut r, "see @ret");
    key(&mut r, KeyCode::Enter);
    r.shared.at.answer(1, Answer::Listing);
    assert_eq!(answer(&mut r), [emit(Said::Still)]);
    assert!(!r.waits_for_pick());
    assert_eq!(r.draft.text(), "see @ret");
    key(&mut r, KeyCode::Enter);
    r.shared.at.answer(2, Answer::Listing);
    let shared = Arc::clone(&r.shared);
    let walk = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(40));
        shared
            .at
            .answer(2, Answer::Row("src/net/retry.rs".to_owned()));
    });
    answer(&mut r);
    assert!(walk.join().is_ok());
    assert_eq!(r.draft.text(), "see @src/net/retry.rs ");
    typed(&mut r, "@old");
    key(&mut r, KeyCode::Enter);
    r.shared.at.answer(3, Answer::Lost);
    assert_eq!(answer(&mut r), [emit(Said::Lost)]);
}

#[test]
fn skills_and_files_share_one_acts_and_key_flow() {
    let mut r = reader(true);
    typed(&mut r, "look /re");
    assert_eq!(listing(&r).as_deref(), Some("review"));
    key(&mut r, KeyCode::Tab);
    typed(&mut r, "and @README.md ");
    assert_eq!(marked(&r), ["/review", "@README.md"]);
    let out = send(&mut r);
    let skills_and_paths = out.iter().find_map(|input| match input {
        Input::File(Said::Brought { paths, skills, .. }) => Some((paths.clone(), skills.clone())),
        _ => None,
    });
    assert_eq!(
        skills_and_paths,
        Some((vec!["README.md".into()], vec!["review".into()]))
    );
    // Enter on a skill that cannot be loaded sends nothing and says why.
    typed(&mut r, "do /broken");
    assert_eq!(
        key(&mut r, KeyCode::Enter),
        [emit(Said::Off("it does not read".to_owned()))]
    );
    key(&mut r, KeyCode::Esc);
    assert_eq!(
        sent_skills(&mut r),
        (vec![], "do /broken".to_owned(), vec![])
    );
}

/// Wiring test for `words::focus` and `words::enter` on `paths::Files`:
/// a better row arriving after a frame leaves focus held and Enter takes the
/// row that was shown (#1687).
#[test]
fn files_focus_stays_held_when_a_better_row_arrives_after_a_frame() {
    let mut files = Files::default();
    files.now(Some(Word {
        at: 0,
        letters: "ret".to_owned(),
    }));
    files.found(Found {
        letters: "ret".to_owned(),
        paths: vec!["src/net/retry.rs".to_owned(), "src/ret_old.rs".to_owned()],
        all: 2,
        listing: true,
        ..Found::default()
    });
    assert_eq!(files.focused().as_deref(), Some("src/net/retry.rs"));
    files.drawn();
    // Better row arrives above `src/net/retry.rs`: focus stays on shown row.
    files.found(Found {
        letters: "ret".to_owned(),
        paths: vec![
            "ret".to_owned(),
            "src/net/retry.rs".to_owned(),
            "src/ret_old.rs".to_owned(),
        ],
        all: 3,
        listing: false,
        ..Found::default()
    });
    assert_eq!(files.focused().as_deref(), Some("src/net/retry.rs"));
    assert_eq!(
        files.decide_enter(None),
        Some(Enter::Take("src/net/retry.rs"))
    );
}
