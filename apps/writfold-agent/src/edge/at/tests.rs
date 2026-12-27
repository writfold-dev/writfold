use super::*;
use crossterm::event::Event as Terminal;

const FILES: [&str; 3] = ["README.md", "src/net/retry.rs", "src/lru.rs"];

fn reader(complete: bool) -> Reader {
    let reader = Reader::default();
    let files: BTreeSet<String> = FILES.map(str::to_owned).into();
    reader.shared.at.walked(Arc::new(files), complete);
    reader
}

fn key(reader: &mut Reader, code: KeyCode) -> Vec<Input> {
    reader.read(Terminal::Key(KeyEvent::new(code, KeyModifiers::NONE)))
}

fn typed(reader: &mut Reader, text: &str) -> Vec<Input> {
    text.chars()
        .flat_map(|c| key(reader, KeyCode::Char(c)))
        .collect()
}

fn paste(reader: &mut Reader, text: &str) -> Vec<Input> {
    reader.read(Terminal::Paste(text.to_owned()))
}

/// The paths and the names not looked up that went with what was sent.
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

/// Enter with the loop saying no row: the prompt goes.
fn send(reader: &mut Reader) -> Vec<Input> {
    let mut out = key(reader, KeyCode::Enter);
    if reader.waits_for_pick() {
        out.extend(reader.answered(None));
    }
    out
}

#[test]
fn a_typed_name_brings_its_file_and_a_pasted_or_closed_one_does_not() {
    let mut r = reader(true);
    typed(&mut r, "see @README.md now");
    assert_eq!(brought(&send(&mut r)).0, ["README.md"]);
    // Sent straight after the name, with no space.
    typed(&mut r, "@src/net/retry.rs");
    assert_eq!(brought(&send(&mut r)).0, ["src/net/retry.rs"]);
    paste(&mut r, "see @README.md");
    typed(&mut r, " ");
    assert_eq!(brought(&send(&mut r)).0, Vec::<String>::new());
    paste(&mut r, "@READ");
    typed(&mut r, "ME.md ");
    assert_eq!(brought(&send(&mut r)).0, Vec::<String>::new());
    typed(&mut r, "@README.md");
    key(&mut r, KeyCode::Esc);
    typed(&mut r, " ");
    assert_eq!(brought(&send(&mut r)).0, Vec::<String>::new());
    typed(&mut r, "@lru_cache @types/node ");
    assert_eq!(brought(&send(&mut r)), (Vec::new(), Vec::new()));
    // A pasted word with a key in it: a row taken makes it a path.
    paste(&mut r, "@README.m");
    typed(&mut r, "d");
    key(&mut r, KeyCode::Tab);
    r.answered(Some("README.md".to_owned()));
    assert_eq!(brought(&send(&mut r)).0, ["README.md"]);
}

#[test]
fn a_name_the_walk_has_not_reached_is_looked_up_and_no_key_waits() {
    let mut r = reader(false);
    let out = typed(&mut r, "@new.rs ");
    assert!(out.contains(&said(Said::LookUp("new.rs".to_owned()))));
    assert!(!r.waits_for_pick());
    // Sent before the answer: the word goes as text, and is named.
    let out = send(&mut r);
    assert_eq!(brought(&out), (Vec::new(), vec!["new.rs".to_owned()]));
    // Answered before the send: the word is a path.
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
    assert_eq!(out, [said(Said::Take(word, 1))]);
    // No key is read until the answer, so these come after it.
    assert!(r.waits_for_pick());
    r.answered(Some("src/net/retry.rs".to_owned()));
    typed(&mut r, "why");
    assert_eq!(r.draft.text(), "a @src/net/retry.rs why");
    assert_eq!(r.draft.paths(), ["src/net/retry.rs"]);
    // An edit inside the path makes it text again.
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
    assert!(key(&mut r, KeyCode::Tab).contains(&said(Said::Full)));
    assert_eq!(r.draft.paths().len(), paths::MOST);
    assert_eq!(paths::MOST, writfold_core::native::batch::MAX_CALLS);
}

/// Every path of a sent prompt was typed by keys or taken from a row,
/// whatever the order of keys, pastes, recalls and Esc: what pastes alone
/// build has none.
#[test]
fn pastes_and_recalls_alone_never_make_a_path() {
    let pieces = [
        "@README.md",
        "@",
        "READ",
        "ME.md",
        " ",
        "x ",
        "@src/lru.rs ",
    ];
    let mut seed = 7_u64;
    for _ in 0..400 {
        let mut r = reader(true);
        for _ in 0..6 {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let pick = usize::try_from(seed >> 33).unwrap_or(0);
            let piece = pieces.get(pick % pieces.len()).copied().unwrap_or(" ");
            match pick % 3 {
                0 | 1 => drop(paste(&mut r, piece)),
                _ => drop(key(&mut r, KeyCode::Esc)),
            }
        }
        // A space after it, which is the operator's key.
        typed(&mut r, " ");
        assert_eq!(r.draft.paths(), Vec::<String>::new(), "{}", r.draft.text());
    }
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
    assert_eq!(r.draft.paths(), Vec::<String>::new(), "Tab picks nothing");
    assert!(r.draft.word().is_some(), "the list stays open");
    // A space ends the path: the folder, as typed.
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

/// The loop answers after the reader gave up: that answer is not the next
/// pick's.
#[test]
fn a_late_answer_picks_nothing_for_the_next_word() {
    let mut r = reader(true);
    typed(&mut r, "@ret");
    key(&mut r, KeyCode::Tab);
    r.unanswered();
    r.shared
        .at
        .answer(1, Answer::Row("src/net/retry.rs".to_owned()));
    typed(&mut r, " @lr");
    key(&mut r, KeyCode::Tab);
    answer(&mut r);
    assert_eq!(r.draft.text(), "@ret @lr");
    assert_eq!(r.draft.paths(), Vec::<String>::new());
}

/// #1703: while the tree is walked, no row is not "no row". Enter waits for
/// one, and sends nothing when none comes in time.
#[test]
fn enter_while_the_tree_is_walked_sends_nothing() {
    let mut r = reader(true);
    typed(&mut r, "see @ret");
    key(&mut r, KeyCode::Enter);
    r.shared.at.answer(1, Answer::Listing);
    assert_eq!(answer(&mut r), [said(Said::Still)]);
    assert!(!r.waits_for_pick());
    assert_eq!(r.draft.text(), "see @ret");
    // The row comes within the wait.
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
    // Tab is told the same.
    typed(&mut r, "@old");
    key(&mut r, KeyCode::Tab);
    r.shared.at.answer(3, Answer::Listing);
    assert_eq!(answer(&mut r), [said(Said::Still)]);
    // The row in focus is gone: neither it nor its neighbour is taken.
    key(&mut r, KeyCode::Enter);
    r.shared.at.answer(4, Answer::Lost);
    assert_eq!(answer(&mut r), [said(Said::Lost)]);
    assert_eq!(r.draft.text(), "see @src/net/retry.rs @old");
    typed(&mut r, " ");
    // The walk ended with nothing: Enter sends what is typed.
    typed(&mut r, "@zz");
    key(&mut r, KeyCode::Enter);
    r.shared.at.answer(5, Answer::Nothing);
    let out = answer(&mut r);
    assert!(
        out.iter()
            .any(|one| matches!(one, Input::Submit(text) if text.ends_with("@zz"))),
        "{out:?}"
    );
}

/// The loop is told where the paths stand, for the tone and the count
/// (#1050): a pasted word is not one, and an edited one stops being one.
#[test]
fn the_loop_is_told_where_the_paths_stand() {
    let marks = |out: &[Input]| {
        out.iter().rev().find_map(|input| match input {
            Input::File(Said::Marks(places)) => Some(places.clone()),
            _ => None,
        })
    };
    let mut r = reader(true);
    assert_eq!(marks(&paste(&mut r, " @README.md and ")), None);
    let out = typed(&mut r, "@src/lru.rs ");
    assert_eq!(marks(&out), Some(vec![(16, 27)]));
    // What goes with the prompt names them in the text as sent: the space
    // the paste began with is the paste's, and goes.
    let sent = send(&mut r);
    let places = sent.iter().find_map(|input| match input {
        Input::File(Said::Brought { places, .. }) => Some(places.clone()),
        _ => None,
    });
    assert_eq!(places, Some(vec![(16, 27)]));
    assert_eq!(marks(&sent), Some(Vec::new()));
    typed(&mut r, "@src/lru.rs ");
    key(&mut r, KeyCode::Left);
    let edited = key(&mut r, KeyCode::Backspace);
    assert_eq!(marks(&edited), Some(Vec::new()));
}

/// Two messages taken back may be more than a prompt holds: Enter sends
/// nothing, the draft stands and why is said after it.
#[test]
fn a_draft_over_the_limit_is_not_sent() {
    let mut r = reader(true);
    let two = "a".repeat(crate::editor::MOST + 1);
    r.draft.bring_back(&two);
    let out = send(&mut r);
    assert!(!out.iter().any(|input| matches!(input, Input::Submit(_))));
    assert!(
        matches!(out.last(), Some(Input::File(Said::Over(_)))),
        "{}",
        out.len()
    );
    assert_eq!(r.draft.text(), two);
}
