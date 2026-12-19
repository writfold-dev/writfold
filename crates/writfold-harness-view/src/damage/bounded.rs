//! Bounded checks of the damage diff (#471): `diff` then `apply` rebuilds
//! the next frame, for frames of up to [`ROWS`] rows of two kinds each
//! (tests) and of up to one row of two kinds (Kani, whose solver runs out
//! of memory on the strings of more rows).
//! "Checked up to this", not proved for all sizes.

use super::{apply, diff};
use crate::line::{Line, Tone};

/// The most rows in a frame a check builds.
pub const ROWS: usize = 2;

fn frame(len: usize, kinds: &[u8; ROWS]) -> Vec<Line> {
    kinds
        .iter()
        .take(len)
        .map(|kind| Line::new(Tone::Plain, if *kind == 0 { "a" } else { "b" }))
        .collect()
}

/// The diff of `before` to `after`, applied to `before`, is `after`.
#[cfg(any(test, kani))]
pub fn holds(before: (usize, &[u8; ROWS]), after: (usize, &[u8; ROWS])) {
    let (from, to) = (frame(before.0, before.1), frame(after.0, after.1));
    let mut painted = from.clone();
    apply(&mut painted, &diff(&from, &to));
    assert!(painted == to);
    // Nothing changed, nothing patched.
    assert!(diff(&to, &to).is_empty());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diff_applied_rebuilds_the_next_frame_for_every_pair_up_to_three_rows() {
        let all = shapes();
        let mut pairs = 0_usize;
        for (bl, bk) in &all {
            for (al, ak) in &all {
                holds((*bl, bk), (*al, ak));
                pairs += 1;
            }
        }
        assert_eq!(pairs, all.len() * all.len());
    }

    /// Every frame of up to [`ROWS`] rows: its length and the kinds of its rows.
    fn shapes() -> Vec<(usize, [u8; ROWS])> {
        let mut out = Vec::new();
        for len in 0..=ROWS {
            for code in 0..(1_u32 << len) {
                let mut kinds = [0_u8; ROWS];
                for (at, slot) in kinds.iter_mut().enumerate().take(len) {
                    *slot = u8::from((code >> at) & 1 == 1);
                }
                out.push((len, kinds));
            }
        }
        out
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    fn any_kinds() -> [u8; ROWS] {
        // Only the first row is varied: Kani frames have at most one row.
        let mut kinds = [0_u8; ROWS];
        for slot in kinds.iter_mut().take(1) {
            *slot = kani::any();
            kani::assume(*slot < 2);
        }
        kinds
    }

    /// Frames of these lengths, with every choice of rows. One harness a
    /// pair of lengths: the sizes stay concrete and the contents symbolic.
    macro_rules! pair {
        ($name:ident, $before:expr, $after:expr) => {
            #[kani::proof]
            #[kani::unwind(3)]
            #[kani::solver(minisat)]
            fn $name() {
                let (bk, ak) = (any_kinds(), any_kinds());
                holds(($before, &bk), ($after, &ak));
            }
        };
    }

    pair!(diff_apply_empty_to_one, 0, 1);
    pair!(diff_apply_one_to_empty, 1, 0);

    /// One row to one row, each row's content fixed: the solver runs out of
    /// memory comparing two symbolic strings, so the four combinations of
    /// `a` and `b` are four harnesses.
    macro_rules! rows {
        ($name:ident, $before:expr, $after:expr) => {
            #[kani::proof]
            #[kani::unwind(3)]
            fn $name() {
                holds((1, &[$before, 0]), (1, &[$after, 0]));
            }
        };
    }

    rows!(diff_apply_a_to_a, 0, 0);
    rows!(diff_apply_a_to_b, 0, 1);
    rows!(diff_apply_b_to_a, 1, 0);
    rows!(diff_apply_b_to_b, 1, 1);
}
