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

/// Painter clip (#1799): at every width 20..=300, a row of any content
/// (exact width, overflowing, wide glyphs landing across the edge, filled)
/// leaves the rows under it where they were and uses the last column.
#[test]
fn painter_clips_every_row_at_width_and_uses_the_last_column() -> io::Result<()> {
    for width in [20_u16, 21, 39, 40, 59, 60, 79, 80, 119, 120, 200, 300]
        .into_iter()
        .chain(20..=300)
    {
        let w = usize::from(width);
        let exact = format!("{}Z", "a".repeat(w.saturating_sub(1)));
        let over = format!("{}OVERFLOW", "b".repeat(w));
        let wide_edge = format!("{}界TAIL", "c".repeat(w.saturating_sub(1)));
        let below = "BELOW-ROW-ANCHOR";

        // Full screen: every row clipped, last column filled, below row unmoved.
        let mut full = Inline::new(Vec::new());
        full.set_width(w);
        full.go_full(6)?;
        full.paint(Frame {
            commit: Vec::new(),
            live: vec![
                Line::new(Tone::Plain, exact.clone())
                    .filled(writfold_harness_view::line::Fill::Band),
                Line::new(Tone::Plain, over.clone()),
                Line::new(Tone::Plain, wide_edge.clone()),
                Line::new(Tone::Plain, below),
            ],
            fixed: 4,
            cursor: None,
        })?;
        let mut vt = vt100::Parser::new(6, width, 0);
        vt.process(full.wrote());
        let scr = vt.screen();
        let r_exact = scr.rows(0, width).nth(2).unwrap_or_default();
        let r_over = scr.rows(0, width).nth(3).unwrap_or_default();
        let r_wide = scr.rows(0, width).nth(4).unwrap_or_default();
        let r_below = scr.rows(0, width).nth(5).unwrap_or_default();
        assert_eq!(r_exact, exact, "full w={w}: last column must be used");
        assert_eq!(r_over, "b".repeat(w), "full w={w}: overflow must clip");
        assert_eq!(
            r_wide,
            "c".repeat(w.saturating_sub(1)),
            "full w={w}: wide glyph across edge must not split or wrap"
        );
        assert_eq!(r_below, below, "full w={w}: row below must not move");

        // Inline screen: same invariant when rows hit width W or exceed it.
        let mut inl = Inline::new(Vec::new());
        inl.set_width(w);
        inl.starts_at(0, 6);
        inl.paint(frame(&[], &[&exact, &over, &wide_edge, below]))?;
        let mut vt2 = vt100::Parser::new(6, width, 0);
        vt2.process(inl.wrote());
        let scr2 = vt2.screen();
        assert_eq!(scr2.rows(0, width).next().unwrap_or_default(), exact);
        assert_eq!(
            scr2.rows(0, width).nth(1).unwrap_or_default(),
            "b".repeat(w)
        );
        assert_eq!(
            scr2.rows(0, width).nth(2).unwrap_or_default(),
            "c".repeat(w.saturating_sub(1))
        );
        assert_eq!(scr2.rows(0, width).nth(3).unwrap_or_default(), below);
    }
    Ok(())
}
