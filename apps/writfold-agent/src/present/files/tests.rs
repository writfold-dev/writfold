//! What the loop says under the list of files (#1703).
use super::*;
use crate::theme::cells;
use writfold_harness_view::{
    paths::{Found, Word},
    status::Fields,
};

/// Taken here: no input is left for the loop.
fn say(present: &mut Present, said: Said) -> bool {
    present.files_input(Input::File(said)).is_none()
}

fn found(paths: &[&str], listing: bool) -> Said {
    Said::Rows(Found {
        letters: "a".to_owned(),
        paths: paths.iter().map(|path| (*path).to_owned()).collect(),
        all: paths.len(),
        listing,
        ..Found::default()
    })
}

#[test]
fn that_the_files_are_listed_is_said_until_the_walk_ends() {
    let mut present = Present::new(Fields::default(), cells);
    let word = Word {
        at: 0,
        letters: "a".to_owned(),
    };
    assert!(say(&mut present, Said::Word(Some(word))));
    for rows in [found(&[], false), found(&["a.rs"], false)] {
        assert!(say(&mut present, Said::Still));
        assert_eq!(present.note.as_deref(), Some(STILL));
        assert!(say(&mut present, found(&[], true)));
        assert_eq!(present.note.as_deref(), Some(STILL), "the walk still runs");
        assert!(say(&mut present, rows));
        assert_eq!(present.note, None);
    }
    // Another note is not the walk's to end.
    assert!(say(&mut present, Said::Doubled));
    assert!(say(&mut present, found(&["a.rs"], false)));
    assert_eq!(present.note.as_deref(), Some(DOUBLED));
}
