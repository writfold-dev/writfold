//! What a frame need not write again (#1807): rows that only changed place,
//! which the terminal moves itself, and the start of a row that only grew.
//! The painters use both only where they know what the screen shows.
use writfold_harness_view::line::Line;

/// Rows that go up or down by `by` places within a run of rows; as many
/// blank ones come in at the other end.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Moved {
    Up(usize),
    Down(usize),
}

/// What the sequences of a move cost, about: a move has to save more.
const COST: usize = 40;

/// Whether rows that are pushed down cost more to write than to move.
pub fn worth(rows: &[Line]) -> bool {
    rows.iter().map(|row| row.text.len()).sum::<usize>() > COST
}

/// The move that leaves the least to write, if one is worth its bytes.
/// `weight` is what a row costs to write.
pub fn between<T: PartialEq>(was: &[T], now: &[T], weight: impl Fn(&T) -> usize) -> Option<Moved> {
    if was.len() != now.len() {
        return None;
    }
    // What stands right when `was[skip..]` lies over `now`, or the reverse.
    let right = |was: &[T], now: &[T]| -> usize {
        let pairs = was.iter().zip(now).filter(|(was, now)| was == now);
        pairs.map(|(_, now)| weight(now)).sum()
    };
    let up = |by| right(was.get(by..).unwrap_or_default(), now);
    let down = |by| right(was, now.get(by..).unwrap_or_default());
    let all: usize = now.iter().map(&weight).sum();
    let still = up(0);
    if all.saturating_sub(still) <= COST {
        return None;
    }
    (1..now.len())
        .flat_map(|by| [(up(by), Moved::Up(by)), (down(by), Moved::Down(by))])
        .filter(|(saved, _)| *saved > still.saturating_add(COST))
        // The first of equals: the shortest move.
        .reduce(|best, one| if one.0 > best.0 { one } else { best })
        .map(|(_, moved)| moved)
}

/// What the rows show after the move.
pub fn apply<T: Clone>(rows: &mut [T], moved: Moved, blank: &T) {
    let len = rows.len();
    let fill = match moved {
        Moved::Up(by) => {
            rows.rotate_left(by.min(len));
            len.saturating_sub(by)..len
        }
        Moved::Down(by) => {
            rows.rotate_right(by.min(len));
            0..by.min(len)
        }
    };
    if let Some(fill) = rows.get_mut(fill) {
        fill.fill(blank.clone());
    }
}

/// The sequences of the move in a run of `len` rows, as (row to go to,
/// lines to delete or insert there). What is under the run is where it was
/// after the second.
pub fn steps(moved: Moved, len: usize) -> [(usize, String); 2] {
    let (from, to, by) = match moved {
        Moved::Up(by) => (0, len.saturating_sub(by), by),
        Moved::Down(by) => (len.saturating_sub(by), 0, by),
    };
    [(from, format!("\x1b[{by}M")), (to, format!("\x1b[{by}L"))]
}

/// Where the new end of a row that only grew begins: its byte and its cell.
/// None when the cells before it are not the same in every look, or when
/// terminals differ in how wide they are.
pub fn grew(was: &Line, now: &Line) -> Option<(usize, usize)> {
    let end = now.text.strip_prefix(was.text.as_str())?;
    let cut = was.text.len();
    let marks = |line: &Line| line.marks.iter().filter(|(at, _)| *at < cut).count();
    let styled = was.tone == now.tone
        && was.fill == now.fill
        && marks(was) == marks(now)
        && was
            .marks
            .iter()
            .zip(&now.marks)
            .take(marks(was))
            .all(|(a, b)| a == b);
    if cut == 0
        || !styled
        || end
            .chars()
            .next()
            .is_some_and(|letter| cells(letter).is_none())
    {
        return None;
    }
    let mut column = 0_usize;
    for letter in was.text.chars() {
        column = column.saturating_add(cells(letter)?);
    }
    Some((cut, column))
}

/// Go to a cell of the row.
pub fn to_column(out: &mut String, cells: usize) {
    use std::fmt::Write as _;
    // Writing to a string does not fail.
    if write!(out, "\x1b[{}G", cells.saturating_add(1)).is_err() {}
}

/// The cells of a letter that every terminal gives the same number, whatever
/// stands beside it. Marks, joined signs and pictures are none of these, nor
/// are the letters that an East Asian terminal draws wide.
fn cells(letter: char) -> Option<usize> {
    use unicode_width::UnicodeWidthChar as _;
    let cells = letter.width().filter(|cells| *cells > 0)?;
    // The prompt's own sign is the one of its block that is never a picture.
    let sign = ('\u{2600}'..='\u{27bf}').contains(&letter) && letter != '❯';
    let sure = letter.width_cjk() == Some(cells) && !sign;
    (sure && letter < '\u{1f000}').then_some(cells)
}

#[cfg(test)]
mod random;
#[cfg(test)]
mod screens_tests;
#[cfg(test)]
mod tests;
