use super::*;
use crate::status::{Held, hints};

fn room(width: usize) -> Room {
    Room {
        width,
        measure: |_| 1,
        draw: crate::markdown::Draw::Full,
    }
}

/// Golden rows: a selection while it is made and each of its endings.
#[test]
fn each_ending_at_100_and_60_columns() {
    let picked = Picked {
        lines: 4,
        characters: 70,
    };
    let endings = [
        Copying::Selecting(picked),
        Copying::Copied(picked, "wl-copy"),
        Copying::Sent(picked),
        Copying::Failed("xclip: Error: Can't open display".to_owned()),
        Copying::Failed(
            "no clipboard program was found, and 212 KB is too much to send to the terminal"
                .to_owned(),
        ),
    ];
    let rows = |width| {
        endings
            .iter()
            .map(|ending| copy_row(ending, ("╰─ ", None), &[], room(width)).text)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        rows(100),
        [
            "╰─ » selecting · 4 lines, 70 characters · let go to copy · esc drops it",
            "╰─ ✓ copied 4 lines, 70 characters · with wl-copy",
            "╰─ ✓ sent 4 lines, 70 characters to the terminal · not there? shift+drag selects in the terminal",
            "╰─ ✗ not copied: xclip: Error: Can't open display · shift+drag selects in the terminal",
            "╰─ ✗ not copied: no clipboard program was found, and 212 KB is too much to send to the terminal",
        ]
    );
    assert_eq!(
        rows(60),
        [
            "╰─ » selecting · 4 lines, 70 characters · let go to copy",
            "╰─ ✓ copied 4 lines, 70 characters · with wl-copy",
            "╰─ ✓ sent 4 lines, 70 characters to the terminal",
            "╰─ ✗ not copied: xclip: Error: Can't open display",
            "╰─ ✗ not copied: no clipboard program was found, and 212 KB…",
        ]
    );
}

#[test]
fn the_hints_follow_and_a_pager_says_it_before_its_row_count() {
    let copied = Copying::Copied(
        Picked {
            lines: 1,
            characters: 1,
        },
        "clip.exe",
    );
    let keys = hints(Held::Pager);
    let row = copy_row(
        &copied,
        ("", Some("output · rows 1–8 of 8")),
        &keys,
        room(100),
    );
    let want = "✓ copied 1 character · output · rows 1–8 of 8 · ";
    assert!(row.text.starts_with(want), "{}", row.text);
    let first = row.runs().next();
    assert_eq!(first, Some((Tone::Good, "✓ copied 1 character")));
    let row = copy_row(&copied, ("╰─ ", None), &keys, room(100));
    let want = "╰─ ✓ copied 1 character · with clip.exe · ";
    assert!(row.text.starts_with(want), "{}", row.text);
}

#[test]
fn lines_and_characters_are_counted_without_the_line_ends() {
    let picked = Picked::of("ab\n\n界");
    assert_eq!((picked.lines, picked.characters), (3, 3));
    assert_eq!(picked.words(), "3 lines, 3 characters");
}
