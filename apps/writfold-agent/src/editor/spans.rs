//! The arithmetic of ranges under a prompt's pastes (#1463): whole numbers
//! only, no text and no loop, so Kani goes over every value
//! (`scripts/bounded`). A range is `(from, to)` in bytes, `from < to`.

/// A paste folds when it has more lines than the prompt shows rows of, or
/// more characters than those rows hold at 80 columns.
const MOST_LINES: usize = 6;
const MOST_CHARACTERS: usize = 480;

/// Whether a paste of so many lines and characters folds.
pub fn folds(lines: usize, characters: usize) -> bool {
    lines > MOST_LINES || characters > MOST_CHARACTERS
}

/// `at` after `edit`: `(start, end, len)`, the bytes `start..end` became
/// `len` bytes. None when the edit took all of it. What is put at a range's
/// very start or end is outside it.
pub fn moved(at: (usize, usize), edit: (usize, usize, usize)) -> Option<(usize, usize)> {
    let (start, end, len) = edit;
    let shift = |byte: usize| {
        byte.saturating_sub(end.saturating_sub(start))
            .saturating_add(len)
    };
    let from = match at.0 {
        byte if byte < start => byte,
        byte if byte >= end => shift(byte),
        _ => start,
    };
    let to = match at.1 {
        byte if byte <= start => byte,
        byte if byte >= end => shift(byte),
        _ => start,
    };
    (from < to).then_some((from, to))
}

/// The range a key deletes that would delete `taken`, beside the folded
/// `block`: the whole block where `taken` reaches inside it.
pub fn widen(taken: (usize, usize), block: (usize, usize)) -> (usize, usize) {
    let inside = taken.0 < taken.1 && taken.0 < block.1 && taken.1 > block.0;
    match inside {
        true => (taken.0.min(block.0), taken.1.max(block.1)),
        false => taken,
    }
}

/// Where a move ends.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Place {
    At(usize),
    /// On the folded block: it would have ended inside.
    On,
}

/// Where a move that would end at byte `to` ends, beside the folded `block`.
pub fn settle(to: usize, block: (usize, usize)) -> Place {
    match block.0 < to && to < block.1 {
        true => Place::On,
        false => Place::At(to),
    }
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
