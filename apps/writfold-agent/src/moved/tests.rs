//! When rows are moved and when a row is written from its new end.
use super::*;
use crate::inline::Inline;
use std::io;
use writfold_harness_view::{
    line::{Fill, Tone},
    live::Frame,
};

/// Nine rows of an answer over a prompt.
fn rows(from: usize) -> Frame {
    let row = |at| Line::new(Tone::Plain, format!("row {at} of a long answer"));
    let mut live: Vec<Line> = (from..from.saturating_add(9)).map(row).collect();
    live.push(Line::new(Tone::Plain, "prompt"));
    Frame {
        commit: Vec::new(),
        live,
        fixed: 1,
        cursor: None,
    }
}

/// Every frame is one synchronized update, moves and all: a terminal that
/// knows them shows no half of it.
#[test]
fn a_moved_frame_is_inside_one_synchronized_update() -> io::Result<()> {
    let mut screen = Inline::new(Vec::new());
    screen.starts_at(5, 40);
    screen.paint(rows(0))?;
    let first = screen.wrote().len();
    screen.paint(rows(2))?;
    let wrote = screen.wrote().get(first..).unwrap_or_default();
    let wrote = String::from_utf8_lossy(wrote).into_owned();
    assert!(
        wrote.contains("\x1b[2M") && wrote.contains("\x1b[2L"),
        "{wrote:?}"
    );
    let (begin, end) = (crate::inline::BEGIN, crate::inline::END);
    assert!(wrote.starts_with(begin) && wrote.ends_with(end));
    assert_eq!(
        (wrote.matches(begin).count(), wrote.matches(end).count()),
        (1, 1)
    );
    Ok(())
}

#[test]
fn only_a_row_whose_cells_are_sure_is_written_from_its_new_end() {
    let plain = |text: &str| Line::new(Tone::Plain, text);
    let cut = |was: &str, now: &str| grew(&plain(was), &plain(now));
    assert_eq!(cut("one", "one two"), Some((3, 3)));
    assert_eq!(cut("漢字", "漢字 two"), Some((6, 4)));
    // A mark joins the last letter; a joiner, a picture and a letter that
    // some terminals draw wide leave the column open.
    assert_eq!(cut("one", "one\u{301}"), None);
    assert_eq!(cut("👩", "👩\u{200d}👧"), None);
    assert_eq!(cut("👩 one", "👩 one two"), None);
    assert_eq!(cut("— one", "— one two"), None);
    assert_eq!(cut("❤", "❤ one"), None);
    assert_eq!(cut("❯ on", "❯ one"), Some((6, 4)));
    assert_eq!(cut("", "one"), None);
    assert_eq!(cut("one", "two"), None);
    // The same text in another look is not the same row.
    let mut marked = plain("");
    marked.push(Tone::Strong, "one");
    marked.push(Tone::Plain, " two");
    assert_eq!(grew(&plain("one"), &marked), None);
    let mut within = plain("o");
    within.push(Tone::Strong, "ne");
    within.push(Tone::Plain, " two");
    assert_eq!(grew(&plain("one"), &within), None);
    let filled = plain("one two").filled(Fill::Band);
    assert_eq!(grew(&plain("one"), &filled), None);
}

/// Nothing is moved from the first row of the screen, nor where something
/// else may have moved the region, until its place is sure again.
#[test]
fn rows_are_moved_only_where_the_region_is_known_to_be() -> io::Result<()> {
    fn moves(screen: &mut Inline<Vec<u8>>) -> io::Result<bool> {
        screen.paint(rows(0))?;
        let before = screen.wrote().len();
        screen.paint(rows(2))?;
        let wrote = screen.wrote().get(before..).unwrap_or_default();
        Ok(String::from_utf8_lossy(wrote).contains("\x1b[2M"))
    }
    let mut screen = Inline::new(Vec::new());
    assert!(!moves(&mut screen)?, "it was never asked");
    screen.starts_at(0, 40);
    assert!(!moves(&mut screen)?, "the first row");
    screen.starts_at(3, 40);
    assert!(moves(&mut screen)?);
    screen.overlay(true)?;
    screen.overlay(false)?;
    assert!(moves(&mut screen)?, "the pager gave back what was there");
    screen.resized()?;
    assert!(!moves(&mut screen)?, "something else wrote");
    let line = Line::new(Tone::Plain, "kept");
    screen.paint(Frame {
        commit: vec![line; 40],
        ..rows(0)
    })?;
    assert!(moves(&mut screen)?, "it ends on the last row now");
    assert_eq!(screen.region_row(39), Some(9));
    Ok(())
}

/// Nothing is taken from the frame before where the screen changed under it.
#[test]
fn a_full_screen_that_changed_is_written_whole() -> io::Result<()> {
    let ways: [fn(&mut crate::full::Page); 2] = [|page| page.sized(12), |page| page.repaint()];
    for way in ways {
        let mut screen = Inline::new(Vec::new());
        screen.full = Some(crate::full::Page::new(12, crate::theme::cells));
        screen.paint(rows(0))?;
        screen.full.as_mut().map(way);
        let before = screen.wrote().len();
        screen.paint(rows(1))?;
        let wrote = screen.wrote().get(before..).unwrap_or_default();
        let wrote = String::from_utf8_lossy(wrote).into_owned();
        assert!((1..10).all(|at| wrote.contains(&format!("row {at} of"))));
        assert!(wrote.contains("prompt") && !wrote.contains("\x1b[1L"));
    }
    Ok(())
}
