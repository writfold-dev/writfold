//! What the inline painter writes.
use super::*;

fn frame(commit: &[&str], live: &[&str]) -> Frame {
    let lines = |rows: &[&str]| rows.iter().map(|r| Line::new(Tone::Plain, *r)).collect();
    Frame {
        commit: lines(commit),
        live: lines(live),
        fixed: 0,
        cursor: None,
    }
}

#[test]
fn an_unchanged_frame_writes_only_its_markers() -> io::Result<()> {
    let mut screen = Inline::new(Vec::new());
    screen.paint(frame(&[], &["a", "b"]))?;
    let first = screen.last_bytes;
    screen.paint(frame(&[], &["a", "b"]))?;
    assert!(screen.last_bytes < first);
    let markers = BEGIN.len() + 2 * HIDE_CURSOR.len() + 1 + END.len();
    assert_eq!(screen.last_bytes, markers);
    Ok(())
}

#[test]
fn the_region_top_is_followed_and_a_press_names_a_row_of_it() -> io::Result<()> {
    let mut screen = Inline::new(Vec::new());
    assert_eq!(screen.region_row(3), None, "unknown until asked");
    screen.starts_at(10, 20);
    screen.paint(frame(&[], &["a", "b", "c"]))?;
    assert_eq!(screen.region_row(9), None);
    assert_eq!(screen.region_row(10), Some(0));
    assert_eq!(screen.region_row(12), Some(2));
    assert_eq!(screen.region_row(13), None);
    // Two rows committed push the region down; a region that no
    // longer fits scrolls the screen and ends on its last row.
    screen.paint(frame(&["x"; 9], &["a", "b", "c"]))?;
    assert_eq!(screen.region_row(17), Some(0));
    assert_eq!(screen.region_row(19), Some(2));
    // A resize keeps a region that ended on the last row there.
    screen.sized(30);
    assert_eq!(screen.region_row(27), Some(0));
    Ok(())
}

#[test]
fn a_resize_repaints_the_live_region_whole() -> io::Result<()> {
    let mut screen = Inline::new(Vec::new());
    screen.paint(frame(&["kept"], &["a", "b"]))?;
    screen.resized()?;
    screen.paint(frame(&[], &["a", "b"]))?;
    let out = String::from_utf8_lossy(&screen.finish()?).into_owned();
    assert_eq!(
        out.matches("kept").count(),
        1,
        "the scrollback is written once"
    );
    assert_eq!(out.matches('a').count(), 2, "the live row is painted again");
    Ok(())
}
