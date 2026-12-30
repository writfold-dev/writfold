//! Unified tests for `/` skills and `@` files over one edge module
//! (#1669, #1686, #1687, #1796): picks with spaces, kill/yank preserving
//! picks, Esc closing the list without changing what acts, folded pastes,
//! and `words::focus` / `words::enter` wiring.
use super::*;
use crate::edge::owner::ScreenOwner;
use crossterm::event::Event as Terminal;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Instant;
use writfold_harness_view::declared::{Declared, Def};
use writfold_harness_view::paths::{Files, Found};

const FILES: [&str; 3] = ["README.md", "src/net/retry.rs", "src/lru.rs"];

struct Harness {
    reader: Reader,
    local: Local,
    owner: ScreenOwner,
}

fn reader(complete: bool) -> Harness {
    let mut local = Local::default();
    let files: BTreeSet<String> = FILES.map(str::to_owned).into();
    local.walked(Arc::new(files), complete);
    let skills = ["broken", "notes", "review", "review-security"].map(|id| Def {
        id: id.to_owned(),
        off: (id == "broken").then(|| "it does not read".to_owned()),
        ..Def::default()
    });
    local.tell_skills(Declared {
        skills: skills.into(),
        agents: Vec::new(),
    });
    Harness {
        reader: Reader::default(),
        local,
        owner: ScreenOwner::default(),
    }
}

fn read(h: &mut Harness, ev: Terminal) -> Vec<Input> {
    h.reader
        .take(ev, (0, 0, Instant::now()), &mut h.local, &mut h.owner)
}

fn key(h: &mut Harness, code: KeyCode) -> Vec<Input> {
    read(h, Terminal::Key(KeyEvent::new(code, KeyModifiers::NONE)))
}

fn ctrl_key(h: &mut Harness, c: char) -> Vec<Input> {
    read(
        h,
        Terminal::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)),
    )
}

fn typed(h: &mut Harness, text: &str) -> Vec<Input> {
    text.chars()
        .flat_map(|c| key(h, KeyCode::Char(c)))
        .collect()
}

fn paste(h: &mut Harness, text: &str) -> Vec<Input> {
    read(h, Terminal::Paste(text.to_owned()))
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

fn send(h: &mut Harness) -> Vec<Input> {
    let mut out = key(h, KeyCode::Enter);
    if h.reader.waits_for_pick() {
        out.extend(h.reader.answered(None, &h.local));
    }
    out
}

fn marked(h: &Harness) -> Vec<String> {
    let text = h.reader.draft.text();
    (h.reader.words.marked_acts.iter())
        .map(|&(from, to)| text.get(from..to).unwrap_or("no place").to_owned())
        .collect()
}

fn sent_skills(h: &mut Harness) -> (Vec<String>, String, Vec<String>) {
    let out = key(h, KeyCode::Enter);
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

fn listing(h: &Harness) -> Option<String> {
    match h.reader.words.skills.as_ref()?.pick(&h.local.skills)? {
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
    paste(&mut r, "see @README.md");
    typed(&mut r, " ");
    assert_eq!(brought(&send(&mut r)).0, Vec::<String>::new());
    paste(&mut r, &"@README.md\n".repeat(9));
    typed(&mut r, " ");
    assert_eq!(brought(&send(&mut r)).0, Vec::<String>::new());
    paste(&mut r, "@READ");
    typed(&mut r, "ME.md ");
    assert_eq!(brought(&send(&mut r)).0, Vec::<String>::new());
    typed(&mut r, "@README.md");
    key(&mut r, KeyCode::Esc);
    assert_eq!(r.reader.words.said, None);
    typed(&mut r, " ");
    assert_eq!(brought(&send(&mut r)).0, ["README.md"]);
    paste(&mut r, "@README.m");
    typed(&mut r, "d");
    key(&mut r, KeyCode::Tab);
    r.reader.answered(Some("README.md".to_owned()), &r.local);
    assert_eq!(brought(&send(&mut r)).0, ["README.md"]);
}

#[test]
fn a_picked_path_with_spaces_survives_paste_kill_and_yank() {
    let mut r = reader(true);
    typed(&mut r, "see @doc");
    key(&mut r, KeyCode::Enter);
    r.reader
        .answered(Some("docs/my file (v2).md".to_owned()), &r.local);
    assert_eq!(r.reader.draft.text(), "see @docs/my file (v2).md ");
    assert_eq!(marked(&r), ["@docs/my file (v2).md"]);
    ctrl_key(&mut r, 'a');
    paste(&mut r, "hi ");
    assert_eq!(marked(&r), ["@docs/my file (v2).md"]);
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
    assert!(!r.reader.waits_for_pick());
    let out = send(&mut r);
    assert_eq!(brought(&out), (Vec::new(), vec!["new.rs".to_owned()]));
    typed(&mut r, "@new.rs ");
    r.local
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
    assert!(r.reader.waits_for_pick());
    r.reader
        .answered(Some("src/net/retry.rs".to_owned()), &r.local);
    typed(&mut r, "why");
    assert_eq!(r.reader.draft.text(), "a @src/net/retry.rs why");
    assert_eq!(r.reader.draft.paths(), ["src/net/retry.rs"]);
    for _ in 0..6 {
        key(&mut r, KeyCode::Left);
    }
    typed(&mut r, "x");
    assert_eq!(r.reader.draft.paths(), Vec::<String>::new());
}

#[test]
fn a_ninth_path_is_refused() {
    let mut r = reader(true);
    for _ in 0..paths::MOST {
        typed(&mut r, "@README.md ");
    }
    typed(&mut r, "@READ");
    assert!(key(&mut r, KeyCode::Tab).contains(&emit(Said::Full)));
    assert_eq!(r.reader.draft.paths().len(), paths::MOST);
    const { assert!(paths::MOST <= writfold_core::native::batch::MAX_CALLS) };
}

#[test]
fn tab_goes_into_a_folder_and_only_enter_or_a_space_picks_it() {
    let folder = |r: &mut Harness| {
        let files: BTreeSet<String> = ["src/", "src/net/", "src/net/retry.rs"]
            .map(str::to_owned)
            .into();
        r.local.walked(Arc::new(files), true);
    };
    let mut r = reader(true);
    folder(&mut r);
    typed(&mut r, "@net");
    key(&mut r, KeyCode::Tab);
    r.reader.answered(Some("src/net/".to_owned()), &r.local);
    assert_eq!(r.reader.draft.text(), "@src/net/");
    assert_eq!(r.reader.draft.paths(), Vec::<String>::new());
    typed(&mut r, " ");
    assert_eq!(r.reader.draft.paths(), ["src/net/"]);
    let mut r = reader(true);
    folder(&mut r);
    typed(&mut r, "@net");
    key(&mut r, KeyCode::Enter);
    r.reader.answered(Some("src/net/".to_owned()), &r.local);
    assert_eq!(r.reader.draft.text(), "@src/net/ ");
    assert_eq!(r.reader.draft.paths(), ["src/net/"]);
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
