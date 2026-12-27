//! The screen's laws over every size.
use super::*;
use crate::cells::{Draw, cells};
use writfold_harness::engine::Engine;

fn one(_: char) -> usize {
    1
}

/// Every size: as many rows as the screen, none wider, the key line last and
/// every row of the table reachable.
#[test]
fn no_size_wraps_or_loses_a_row_of_the_table() {
    let shown = Engine::new().0.modes_shown();
    let here = Here {
        mode: Mode::Auto,
        ceiling: Mode::Open,
    };
    for width in 30..=140 {
        for height in 6..=36 {
            let room = Room {
                width,
                measure: one,
                draw: Draw::Full,
            };
            for mode in order() {
                let mut choosing = Choosing::on(mode);
                let laid = screen(&choosing, &shown, here, room, height, None);
                assert_eq!(laid.rows.len(), height, "{width}x{height}");
                let fits = |line: &Line| cells(&line.text, room.measure) <= width;
                assert!(laid.rows.iter().all(fits), "{width}x{height} {mode:?}");
                choosing.key(Key::Bottom, laid.body.len(), laid.page);
                let end = screen(&choosing, &shown, here, room, height, None);
                assert_eq!(
                    end.top.saturating_add(end.page).min(end.body.len()),
                    end.body.len()
                );
                let last = end.rows.last().map(|line| line.text.clone());
                assert!(last.is_some_and(|text| text.contains("esc")));
            }
        }
    }
}
