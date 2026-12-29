//! Cutting a sequence of character cell-widths to fit a room (#1400).
//!
//! Pure integer arithmetic over measured character widths; never sees text.
//! Proved in `proofs/cells/Cells/Cut.lean`:
//! - `keep_whole`: a sequence that fits is kept whole and unmarked.
//! - `keep_fits`: kept widths plus the mark (when drawn) take at most `room`.
//! - `keep_most`: when marked and cut, one more character would exceed `room`.

/// Which end of the sequence is cut when it does not fit whole.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum End {
    /// Cut the back, keeping a prefix (`widths[..count]` then the mark).
    Back,
    /// Cut the front, keeping a suffix (the mark then `widths[len - count..]`).
    Front,
}

/// How many characters stay and whether the cut mark is drawn.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Kept {
    pub count: usize,
    pub marked: bool,
}

/// Whether all character widths fit in `room` without cutting.
pub fn fits_all(widths: &[usize], room: usize) -> bool {
    let mut used: usize = 0;
    let mut i: usize = 0;
    let mut ok = true;
    while ok && i < widths.len() {
        let w = widths[i];
        if w > room - used {
            ok = false;
        } else {
            used += w;
            i += 1;
        }
    }
    ok
}

/// Longest prefix of `widths` whose sum is at most `budget`.
pub fn keep_back(widths: &[usize], budget: usize) -> usize {
    let mut used: usize = 0;
    let mut i: usize = 0;
    let mut go = true;
    while go && i < widths.len() {
        let w = widths[i];
        if w > budget - used {
            go = false;
        } else {
            used += w;
            i += 1;
        }
    }
    i
}

/// Longest suffix of `widths` whose sum is at most `budget`.
pub fn keep_front(widths: &[usize], budget: usize) -> usize {
    let len = widths.len();
    let mut used: usize = 0;
    let mut count: usize = 0;
    let mut go = true;
    while go && count < len {
        let idx = len - 1 - count;
        let w = widths[idx];
        if w > budget - used {
            go = false;
        } else {
            used += w;
            count += 1;
        }
    }
    count
}

/// How many characters of `widths` stay in `room` with a cut mark of width
/// `mark`, cutting from `end` when the whole sequence does not fit.
pub fn keep(widths: &[usize], room: usize, mark: usize, end: End) -> Kept {
    if fits_all(widths, room) {
        return Kept {
            count: widths.len(),
            marked: false,
        };
    }
    if mark > room {
        return Kept {
            count: 0,
            marked: false,
        };
    }
    let budget = room - mark;
    let count = match end {
        End::Back => keep_back(widths, budget),
        End::Front => keep_front(widths, budget),
    };
    Kept {
        count,
        marked: true,
    }
}

#[cfg(test)]
mod tests {
    use super::{End, Kept, keep};

    #[test]
    fn whole_and_marked_cut_laws() {
        assert_eq!(
            keep(&[1, 1, 1], 3, 1, End::Back),
            Kept {
                count: 3,
                marked: false
            }
        );
        assert_eq!(
            keep(&[1, 1, 1], 2, 1, End::Back),
            Kept {
                count: 1,
                marked: true
            }
        );
        assert_eq!(
            keep(&[2, 2], 3, 1, End::Back),
            Kept {
                count: 1,
                marked: true
            }
        );
        assert_eq!(
            keep(&[2, 2], 2, 1, End::Back),
            Kept {
                count: 0,
                marked: true
            }
        );
        assert_eq!(
            keep(&[2, 2], 0, 1, End::Back),
            Kept {
                count: 0,
                marked: false
            }
        );
        assert_eq!(
            keep(&[1, 2, 1], 3, 1, End::Front),
            Kept {
                count: 1,
                marked: true
            }
        );
        assert_eq!(
            keep(&[1, 2, 1], 4, 1, End::Front),
            Kept {
                count: 3,
                marked: false
            }
        );
    }
}
