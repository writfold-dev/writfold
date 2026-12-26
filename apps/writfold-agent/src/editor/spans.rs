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
mod proofs {
    //! Kani over every value of the integers: checked for the machine's words,
    //! with no bound to state. Each law fails when its function is weakened.
    use super::*;

    /// A range that is not empty.
    fn range() -> (usize, usize) {
        let (from, to): (usize, usize) = (kani::any(), kani::any());
        kani::assume(from < to);
        (from, to)
    }

    /// P3: the range a key deletes holds the block or shares nothing with its
    /// inside, and never shrinks.
    #[kani::proof]
    fn spans_widen() {
        let block = range();
        let taken: (usize, usize) = (kani::any(), kani::any());
        kani::assume(taken.0 <= taken.1);
        let (from, to) = widen(taken, block);
        assert!(from <= taken.0 && to >= taken.1);
        let holds = from <= block.0 && to >= block.1;
        let apart = from == to || to <= block.0 || from >= block.1;
        assert!(holds || apart);
        // And it takes no more: every range that holds what was taken, and the
        // block where that reaches into it, holds the result.
        let least: (usize, usize) = (kani::any(), kani::any());
        let reached = taken.0 < taken.1 && taken.0 < block.1 && taken.1 > block.0;
        kani::assume(least.0 <= taken.0 && least.1 >= taken.1);
        kani::assume(!reached || (least.0 <= block.0 && least.1 >= block.1));
        assert!(least.0 <= from && least.1 >= to);
    }

    /// P4: a move never ends inside a folded block.
    #[kani::proof]
    fn spans_settle() {
        let block = range();
        let to: usize = kani::any();
        match settle(to, block) {
            Place::At(at) => assert!(at == to && (at <= block.0 || at >= block.1)),
            Place::On => assert!(block.0 < to && to < block.1),
        }
    }

    /// P5: two blocks in order and apart stay so, or one is gone, and each lies
    /// in the new text. Two are every case: "in order and apart" is about pairs,
    /// and `moved` acts on each range alone.
    #[kani::proof]
    fn spans_moved() {
        let (first, second) = (range(), range());
        kani::assume(first.1 <= second.0);
        let edit: (usize, usize, usize) = (kani::any(), kani::any(), kani::any());
        let (start, end, len) = edit;
        let text: usize = kani::any();
        kani::assume(start <= end && end <= text && second.1 <= text);
        // A text's length is a `usize` before and after.
        let after = (text - (end - start)).checked_add(len);
        kani::assume(after.is_some());
        let after = after.unwrap_or_default();
        let (a, b) = (moved(first, edit), moved(second, edit));
        // No loop, and no iterator: CBMC unwinds one without end.
        if let Some((from, to)) = a {
            assert!(from < to && to <= after);
        }
        if let Some((from, to)) = b {
            assert!(from < to && to <= after);
        }
        if let (Some(a), Some(b)) = (a, b) {
            assert!(a.1 <= b.0);
        }
        // What is put at a range's very end or start is not in it.
        if start == end && start == first.1 {
            assert!(a == Some(first));
        }
        if start == end && start == first.0 {
            assert!(a == Some((first.0 + len, first.1 + len)));
        }
    }
}
