use super::*;
use writfold_harness_view::paths;

fn press(draft: &mut Draft, code: KeyCode, modifiers: KeyModifiers) {
    draft.key(KeyEvent::new(code, modifiers));
}

fn ctrl(draft: &mut Draft, letter: char) {
    press(draft, KeyCode::Char(letter), KeyModifiers::CONTROL);
}

fn alt(draft: &mut Draft, letter: char) {
    press(draft, KeyCode::Char(letter), KeyModifiers::ALT);
}

/// A draft of `marked`, typed, with the cursor at its `|`.
fn draft(marked: &str) -> Draft {
    let (before, after) = marked.split_once('|').unwrap_or((marked, ""));
    let mut draft = Draft::default();
    assert!(draft.insert(&format!("{before}{after}")).is_ok());
    draft.cursor = before.len();
    draft
}

fn shown(draft: &Draft) -> String {
    let mut text = draft.text.clone();
    text.insert(draft.cursor, '|');
    text
}

fn after(marked: &str, code: KeyCode, modifiers: KeyModifiers) -> String {
    let mut draft = draft(marked);
    press(&mut draft, code, modifiers);
    shown(&draft)
}

#[test]
fn each_key_of_the_table_does_what_it_says() {
    use KeyCode::{Backspace, Char, Delete, End, Enter, Home, Left, Right};
    const NONE: KeyModifiers = KeyModifiers::NONE;
    const CTRL: KeyModifiers = KeyModifiers::CONTROL;
    const ALT: KeyModifiers = KeyModifiers::ALT;
    let two = "ab\ncd ef|gh\nij";
    let start = "ab\n|cd efgh\nij";
    let end = "ab\ncd efgh|\nij";
    let path = "see src/a_b.rs| now";
    for (given, code, modifiers, then) in [
        (two, Char('a'), CTRL, start),
        (two, Home, NONE, start),
        (two, Home, CTRL, "|ab\ncd efgh\nij"),
        (two, Char('e'), CTRL, end),
        (two, End, NONE, end),
        (two, End, CTRL, "ab\ncd efgh\nij|"),
        (two, Char('b'), CTRL, "ab\ncd e|fgh\nij"),
        (two, Left, NONE, "ab\ncd e|fgh\nij"),
        (two, Char('f'), CTRL, "ab\ncd efg|h\nij"),
        (two, Right, NONE, "ab\ncd efg|h\nij"),
        (path, Char('b'), ALT, "see src/a_b.|rs now"),
        (path, Left, CTRL, "see src/a_b.|rs now"),
        ("see src/|a_b.rs", Left, CTRL, "see |src/a_b.rs"),
        ("see| src/a_b.rs", Char('f'), ALT, "see src|/a_b.rs"),
        ("see| src/a_b.rs", Right, CTRL, "see src|/a_b.rs"),
        ("see| src/a_b.rs", Char('F'), ALT, "see src|/a_b.rs"),
        (path, Char('w'), CTRL, "see | now"),
        ("go  see   |", Char('w'), CTRL, "go  |"),
        ("one\ntwo|", Char('w'), CTRL, "one\n|"),
        (path, Backspace, ALT, "see src/a_b.| now"),
        (path, Char('h'), ALT | CTRL, "see src/a_b.| now"),
        ("see |src/a_b.rs", Char('d'), ALT, "see |/a_b.rs"),
        (two, Char('u'), CTRL, "ab\n|gh\nij"),
        (two, Char('k'), CTRL, "ab\ncd ef|\nij"),
        (start, Char('u'), CTRL, start),
        (end, Char('k'), CTRL, end),
        (two, Char('d'), CTRL, "ab\ncd ef|h\nij"),
        (two, Delete, NONE, "ab\ncd ef|h\nij"),
        (two, Backspace, NONE, "ab\ncd e|gh\nij"),
        (two, Enter, ALT, "ab\ncd ef\n|gh\nij"),
        (two, Char('j'), CTRL, "ab\ncd ef\n|gh\nij"),
        ("a\\|b", Enter, NONE, "a\n|b"),
        ("a\\|", Enter, ALT, "a\\\n|"),
        ("a\\|", Char('j'), CTRL, "a\\\n|"),
        // By grapheme: a family and an accent are one step each.
        ("x👩‍💻|", Left, NONE, "x|👩‍💻"),
        ("x e\u{301}界| y", Char('b'), ALT, "x |e\u{301}界 y"),
        ("x e\u{301}界|", Char('w'), CTRL, "x |"),
    ] {
        assert_eq!(
            after(given, code, modifiers),
            then,
            "{code:?} {modifiers:?} on {given:?}"
        );
    }
}

#[test]
fn what_was_deleted_is_put_back_and_outlives_a_cleared_prompt() {
    let mut draft = draft("fix the bug|");
    ctrl(&mut draft, 'y');
    assert_eq!(shown(&draft), "fix the bug|");
    ctrl(&mut draft, 'u');
    // A deletion of nothing keeps what was there.
    ctrl(&mut draft, 'k');
    // Neither does one character.
    ctrl(&mut draft, 'd');
    draft.clear();
    assert_eq!(shown(&draft), "|");
    ctrl(&mut draft, 'y');
    ctrl(&mut draft, 'y');
    assert_eq!(shown(&draft), "fix the bugfix the bug|");
    alt(&mut draft, 'b');
    alt(&mut draft, 'd');
    ctrl(&mut draft, 'a');
    ctrl(&mut draft, 'y');
    assert_eq!(shown(&draft), "bug|fix the bugfix the ");
}

/// A draft that names `a.rs`, picked from the list, with the cursor moved
/// to `back` characters before the end.
fn picked(back: usize) -> Draft {
    let mut draft = Draft::default();
    for letter in "see @a".chars() {
        press(&mut draft, KeyCode::Char(letter), KeyModifiers::NONE);
    }
    let found = draft.word().zip(Some(paths::Picked::taken("a.rs")));
    if let Some((word, path)) = found {
        draft.take(&word, path);
    }
    for letter in "now".chars() {
        press(&mut draft, KeyCode::Char(letter), KeyModifiers::NONE);
    }
    for _ in 0..back {
        press(&mut draft, KeyCode::Left, KeyModifiers::NONE);
    }
    draft
}

#[test]
fn a_picked_path_is_whole_or_it_is_text() {
    assert_eq!(picked(0).places(), [(4, 9)]);
    // Deleting a part of it, from either side or within, unmarks it.
    for (back, letter, key) in [
        (4, 'w', KeyModifiers::CONTROL),
        (6, 'k', KeyModifiers::CONTROL),
        (6, 'u', KeyModifiers::CONTROL),
        (4, 'd', KeyModifiers::CONTROL),
        (6, 'd', KeyModifiers::ALT),
    ] {
        let mut draft = picked(back);
        press(&mut draft, KeyCode::Char(letter), key);
        assert_eq!(draft.places(), [], "{back} {letter} {}", draft.text());
    }
    // Deleted whole and put back, it is picked again.
    let mut draft = picked(0);
    ctrl(&mut draft, 'u');
    assert_eq!(draft.places(), []);
    ctrl(&mut draft, 'y');
    assert_eq!(draft.places(), [(4, 9)]);
    assert_eq!(draft.paths(), ["a.rs"]);
    assert!(draft.word().is_none(), "no list opens on it");
    // Put back against a word, it is text.
    let mut draft = picked(4);
    ctrl(&mut draft, 'w');
    ctrl(&mut draft, 'b');
    ctrl(&mut draft, 'y');
    assert_eq!(draft.text(), "see@a.rs  now");
    assert_eq!(draft.places(), []);
}

/// Letters that are hard to cut: wide, combining, joined and paired ones.
const PIECES: [&str; 14] = [
    "a",
    "z",
    "_",
    " ",
    " ",
    "/",
    "@",
    ".",
    "\\",
    "界",
    "e\u{301}",
    "👩\u{200d}💻",
    "\u{1f1eb}",
    "\n",
];

/// The same numbers on every run (a splitmix).
struct Rng(u64);

impl Rng {
    fn below(&mut self, bound: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        let bound = u64::try_from(bound).unwrap_or_default();
        let drawn = (z ^ (z >> 31)).checked_rem(bound).unwrap_or_default();
        usize::try_from(drawn).unwrap_or_default()
    }
}

/// Over drafts and keys from a fixed seed: the cursor stays on a character,
/// a movement changes no text, and a deletion put back gives the text back.
#[test]
fn keys_keep_the_cursor_on_a_character_and_the_text_whole() {
    let mut rng = Rng(917);
    let mut killed = 0_usize;
    for case in 0..3000 {
        let mut draft = Draft::default();
        let mut text: String = (0..rng.below(24))
            .map(|_| PIECES[rng.below(PIECES.len())])
            .collect();
        // A combining mark on its own joins whatever stands before it.
        if rng.below(4) == 0 {
            text.push('\u{301}');
        }
        assert!(draft.insert(&text).is_ok());
        for _ in 0..24 {
            let before = draft.text.clone();
            if rng.below(2) == 0 {
                let (code, modifiers) = MOVES[rng.below(MOVES.len())];
                press(&mut draft, code, modifiers);
                assert_eq!(draft.text, before, "case {case}: {code:?} moved text");
            } else {
                let (code, modifiers) = KILLS[rng.below(KILLS.len())];
                press(&mut draft, code, modifiers);
                if draft.text != before {
                    killed += 1;
                    ctrl(&mut draft, 'y');
                    assert_eq!(draft.text, before, "case {case}: {code:?}");
                }
            }
            assert!(draft.text.is_char_boundary(draft.cursor), "case {case}");
        }
    }
    assert!(killed > 3000, "the deletions ran: {killed}");
}

const MOVES: [(KeyCode, KeyModifiers); 10] = [
    (KeyCode::Char('a'), KeyModifiers::CONTROL),
    (KeyCode::Char('e'), KeyModifiers::CONTROL),
    (KeyCode::Char('b'), KeyModifiers::CONTROL),
    (KeyCode::Char('f'), KeyModifiers::CONTROL),
    (KeyCode::Char('b'), KeyModifiers::ALT),
    (KeyCode::Char('f'), KeyModifiers::ALT),
    (KeyCode::Home, KeyModifiers::NONE),
    (KeyCode::End, KeyModifiers::NONE),
    (KeyCode::Up, KeyModifiers::NONE),
    (KeyCode::Down, KeyModifiers::NONE),
];

const KILLS: [(KeyCode, KeyModifiers); 5] = [
    (KeyCode::Char('w'), KeyModifiers::CONTROL),
    (KeyCode::Char('u'), KeyModifiers::CONTROL),
    (KeyCode::Char('k'), KeyModifiers::CONTROL),
    (KeyCode::Backspace, KeyModifiers::ALT),
    (KeyCode::Char('d'), KeyModifiers::ALT),
];
