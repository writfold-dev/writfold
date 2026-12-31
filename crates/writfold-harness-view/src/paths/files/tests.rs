//! The golden frames of `docs/design/paths.md`: `letters`, `at60`, `at80`,
//! `at120` and `ascii`. The matched letters are written `[so]`.
use super::*;
use crate::cells::Draw;

fn one(_: char) -> usize {
    1
}

/// The ASCII measure's one trait this needs: an arrow is a word.
fn words(letter: char) -> usize {
    if letter == '↓' { 4 } else { 1 }
}

const LONG: &str = "crates/harbor-client/tests/fixtures/profiles/regional/eu-west/staging/overrides/2026/config.toml";

const ROWS: [(&str, &str); 8] = [
    ("src/config.rs", "changed"),
    ("src/config/", "folder"),
    ("docs/config.md", ""),
    ("tests/config_file.rs", ""),
    ("crates/harbor-client/src/config.rs", ""),
    ("crates/harbor-proxy/src/confine.rs", ""),
    ("crates/harbor-proxy/src/reconfigure.rs", ""),
    (LONG, ""),
];

fn frame(width: usize, measure: fn(char) -> usize) -> Vec<String> {
    let rows: Vec<Row> = (ROWS.iter())
        .map(|(label, right)| Row {
            id: (*label).to_owned(),
            label: (*label).to_owned(),
            right: (*right).to_owned(),
            ..Row::default()
        })
        .collect();
    let room = Room {
        draw: Draw::Full,
        width,
        measure,
    };
    let shown = |line: &Line| {
        let mut out = String::new();
        let mut accent = false;
        let mut marks = line.marks.iter().peekable();
        // The lane is in the accent tone too; it is no match.
        let lane = line.text.find(|c: char| c != ' ' && c != '▸').unwrap_or(0);
        let mut tone = line.tone;
        for (at, letter) in line.text.char_indices() {
            while let Some(&(_, next)) = marks.next_if(|(from, _)| *from <= at) {
                tone = next;
            }
            let now = tone == Tone::Accent && at >= lane;
            if now != accent {
                out.push(if now { '[' } else { ']' });
                accent = now;
            }
            out.push(letter);
        }
        if accent {
            out.push(']');
        }
        out
    };
    draw(&rows, Some(0), "conf", 23, room)
        .iter()
        .map(shown)
        .collect()
}

fn framed(long: &str, right: [&str; 2], more: &str) -> Vec<String> {
    vec![
        format!("▸ src/[conf]ig.rs{}", right[0]),
        format!("  src/[conf]ig/{}", right[1]),
        "  docs/[conf]ig.md".to_owned(),
        "  tests/[conf]ig_file.rs".to_owned(),
        "  crates/harbor-client/src/[conf]ig.rs".to_owned(),
        "  crates/harbor-proxy/src/[conf]ine.rs".to_owned(),
        "  crates/harbor-proxy/src/re[conf]igure.rs".to_owned(),
        format!("  {long}"),
        format!("  {more} 23 more · type to filter"),
    ]
}

const RIGHT: [&str; 2] = [
    "                           changed",
    "                             folder",
];

#[test]
fn the_list_is_the_designs_at_each_width() {
    let whole = LONG.replace("/config.toml", "/[conf]ig.toml");
    assert_eq!(
        frame(100, one),
        framed(
            "…/tests/fixtures/profiles/regional/eu-west/staging/overrides/2026/[conf]ig.toml",
            RIGHT,
            "…"
        )
    );
    assert_eq!(
        frame(60, one),
        framed(
            "…/regional/eu-west/staging/overrides/2026/[conf]ig.toml",
            ["", ""],
            "…"
        )
    );
    assert_eq!(
        frame(80, one),
        framed(
            "…/profiles/regional/eu-west/staging/overrides/2026/[conf]ig.toml",
            RIGHT,
            "…"
        )
    );
    assert_eq!(frame(120, one), framed(&whole, RIGHT, "…"));
}

#[test]
fn in_ascii_a_cut_path_begins_with_three_dots_and_no_tilde_can_come_of_it() {
    assert_eq!(
        frame(100, words),
        framed(
            ".../tests/fixtures/profiles/regional/eu-west/staging/overrides/2026/[conf]ig.toml",
            RIGHT,
            "..."
        )
    );
    for width in 12..130 {
        let rows = frame(width, words);
        let cut = rows.iter().filter(|row| !row.contains("more"));
        for row in cut {
            let path = row
                .get(2..)
                .or_else(|| row.strip_prefix("▸ "))
                .unwrap_or_default();
            assert!(!path.starts_with(['…', '~']), "{width}: {row}");
        }
    }
}

#[test]
fn a_name_longer_than_the_room_is_cut_inside_and_keeps_its_end() {
    let room = Room {
        draw: Draw::Full,
        width: 20,
        measure: one,
    };
    let (path, marks) = cut("a/b/averylongfilename.rs", &[(4, 8)], 10, room);
    assert_eq!(path, "…lename.rs");
    assert!(marks.is_empty(), "{marks:?}");
}

#[test]
fn rows_for_letters_that_changed_are_dropped() {
    let mut files = Files::default();
    let at = |letters: &str| {
        Some(Word {
            at: 0,
            letters: letters.to_owned(),
        })
    };
    assert!(files.now(at("r")));
    assert!(files.now(at("re")));
    let late = |letters: &str, path: &str| Found {
        letters: letters.to_owned(),
        paths: vec![path.to_owned()],
        all: 1,
        ..Found::default()
    };
    files.found(late("r", "old"));
    assert!(!files.ready() && files.focused().is_none());
    files.found(late("re", "new"));
    assert_eq!(files.focused(), Some("new".to_owned()));
    assert!(!files.now(at("re")));
}

#[test]
fn the_list_says_when_nothing_matches_and_while_it_walks() {
    let listed = |letters: &str, listing: bool| {
        let mut files = Files::default();
        files.now(Some(Word {
            at: 0,
            letters: letters.to_owned(),
        }));
        files.found(Found {
            letters: letters.to_owned(),
            listing,
            ..Found::default()
        });
        let room = Room {
            draw: Draw::Full,
            width: 60,
            measure: one,
        };
        let lines = files.lines(room);
        (lines.iter())
            .map(|line| line.text.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        listed("zzz", false),
        [
            "  files · enter picks · esc closes",
            "  no file holds `zzz` · enter sends"
        ]
    );
    assert_eq!(
        listed("", true),
        ["  files · enter picks · esc closes · listing…"]
    );
}

/// The design's `folder` frame: the folder's row, then what it holds.
#[test]
fn a_folder_is_a_row_and_inside_it_the_list_shows_what_it_holds() {
    let listed = |letters: &str, folder: &str, paths: &[&str]| {
        let mut files = Files::default();
        files.now(Some(Word {
            at: 0,
            letters: letters.to_owned(),
        }));
        files.found(Found {
            letters: letters.to_owned(),
            folder: folder.to_owned(),
            paths: paths.iter().map(|path| (*path).to_owned()).collect(),
            all: paths.len(),
            listing: false,
        });
        let room = Room {
            draw: Draw::Full,
            width: 100,
            measure: one,
        };
        (files.lines(room).iter())
            .map(|line| line.text.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        listed("net", "", &["src/net/", "tests/net.rs", "docs/network.md"]),
        [
            "  files · enter picks · esc closes",
            "▸ src/net/         folder",
            "  tests/net.rs",
            "  docs/network.md",
        ]
    );
    let inside = [
        "src/net/client/",
        "src/net/pool/",
        "src/net/mod.rs",
        "src/net/retry.rs",
        "src/net/tls.rs",
    ];
    assert_eq!(
        listed("src/net/", "src/net/", &inside),
        [
            "  src/net/ · enter picks · esc closes",
            "▸ src/net/client/   folder",
            "  src/net/pool/     folder",
            "  src/net/mod.rs",
            "  src/net/retry.rs",
            "  src/net/tls.rs",
        ]
    );
}

fn found(letters: &str, paths: &[&str], listing: bool) -> Found {
    Found {
        letters: letters.to_owned(),
        paths: paths.iter().map(|path| (*path).to_owned()).collect(),
        all: paths.len(),
        listing,
        ..Found::default()
    }
}

/// #1703: a better file found late stands above the row in focus, and the
/// focus stays; another letter begins at the first row.
#[test]
fn a_late_row_takes_no_focus_and_a_letter_starts_anew() {
    let word = |letters: &str| {
        Some(Word {
            at: 0,
            letters: letters.to_owned(),
        })
    };
    let mut files = Files::default();
    files.now(word("a"));
    assert!(files.looking());
    files.found(found("a", &[], true));
    assert!(files.looking(), "no row, and the walk runs");
    files.drawn();
    files.found(found("a", &["old/a"], false));
    assert!(!files.looking());
    files.drawn();
    files.found(found("a", &["a", "old/a"], false));
    assert_eq!(files.focused().as_deref(), Some("old/a"));
    files.drawn();
    files.key(list::Key::Up);
    assert_eq!(files.focused().as_deref(), Some("a"));
    files.key(list::Key::Down);
    files.now(word("a/"));
    files.drawn();
    files.found(found("a/", &["a", "old/a"], false));
    assert_eq!(files.focused().as_deref(), Some("a"));
}

/// The row in focus is gone from the rows: no other is drawn in focus or
/// taken until a key moves there.
#[test]
fn a_row_that_is_gone_leaves_no_focus() {
    let word = Word {
        at: 0,
        letters: "a".to_owned(),
    };
    let mut files = Files::default();
    files.now(Some(word));
    files.found(found("a", &["old/a"], false));
    files.drawn();
    files.found(found("a", &["a", "b/a"], false));
    let room = Room {
        draw: Draw::Full,
        width: 80,
        measure: one,
    };
    let rows = |files: &Files| -> Vec<String> {
        (files.lines(room).into_iter())
            .map(|line| line.text)
            .collect()
    };
    for _ in 0..2 {
        assert!(files.lost());
        assert_eq!(files.focused(), None);
        assert_eq!(
            rows(&files),
            [
                "  files · that file is gone · ↑↓ to another · esc closes",
                "  a",
                "  b/a"
            ]
        );
        files.drawn();
    }
    files.key(list::Key::Down);
    assert!(!files.lost());
    assert_eq!(rows(&files)[1], "▸ a");
}
