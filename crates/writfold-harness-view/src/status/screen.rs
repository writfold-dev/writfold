//! The last row of a screen of its own and of a box (#1380), laid out as
//! the status line's last row is: `esc` first and in the same cells, then
//! the keys, then where the screen has its rows, in the place for news.
use super::{
    Copying, Hint, Pressed,
    cells::{self, Columns},
    copy_row, hints, keys, news,
    row::Row,
};
use crate::{
    layout::Room,
    line::{Line, Tone},
};

/// The cells before the first key of a box, after its corner.
const CORNER: usize = 3;

/// A screen's last row. `keys` are those that act now and `leave` those
/// that go first where they do not all fit; the rest go from the right.
/// `place` says where the screen is, the longest form first. `copy`: a
/// selection that is made, or how its copy ended. `room` is the screen's,
/// which is one cell less than the terminal.
pub fn screen_row(
    (keys, leave): (&[Hint], &[Pressed]),
    place: &[String],
    copy: Option<&Copying>,
    room: Room,
) -> Line {
    // A screen is never the one row of a short terminal.
    let columns: Columns = cells::columns(room.width.saturating_add(1), usize::MAX);
    if let Some(failed @ Copying::Failed(_)) = copy {
        return copy_row(failed, ("  ", None), room);
    }
    let mut row = Row::new(room);
    let drop = [hints::drop_it()];
    let keys = match copy {
        Some(Copying::Selecting(_)) => &drop[..],
        _ => keys,
    };
    let told = copy.and_then(news::copied).unwrap_or_else(|| {
        let forms = place.iter().map(|form| vec![(Tone::Dim, form.clone())]);
        forms.collect()
    });
    let told = news::longest(told, columns, room);
    // Where nothing is to say, the keys have the whole row.
    let end = match told.is_empty() {
        true => columns.edge(),
        false => columns.keys_end(),
    };
    keys::draw(&mut row, keys, leave, (cells::LEFT, end), room);
    if !told.is_empty() {
        row.to(columns.right);
        for (tone, text) in told {
            row.push(tone, &text);
        }
    }
    row.done(room.width)
}

/// The last row of a box: its corner, then as many whole keys as fit.
pub fn box_row(keys: &[Hint], room: Room) -> Line {
    let mut row = Row::new(room);
    row.push(Tone::Faint, "╰─ ");
    keys::draw(&mut row, keys, &[], (CORNER, room.width), room);
    row.done(room.width)
}
