//! The order receipts are judged in, oldest first, with no clock in it:
//! by `seq` (one more than the highest of the receipts it follows), then
//! by file name. Gate receipts, cover rows, statements and delivery
//! check receipts are all sorted with [`cmp`]; a receipt written before it
//! carried `seq` reads as 0.
//!
//! [`less`] and [`precedes`] are translated and proved
//! (`proofs/Writfold/Order.lean`): `precedes` is a strict total order, so
//! the sort has one answer whatever order the files were listed in.
//! Causal heads and deciding over `saw` and pre-`saw` `seq` live here
//! (`heads`, `deciding`, `proofs/Writfold/Union.lean`, #1818).

use alloc::vec::Vec;
use core::cmp::Ordering;

/// Whether byte string `a` sorts strictly before `b`: at the first place
/// they differ, the smaller byte; else the shorter.
pub fn less(a: &[u8], b: &[u8]) -> bool {
    let mut i = 0;
    while i < a.len() && i < b.len() {
        if a[i] != b[i] {
            return a[i] < b[i];
        }
        i += 1;
    }
    a.len() < b.len()
}

/// Whether the receipt `(seq_a, name_a)` is judged before
/// `(seq_b, name_b)`: the lower `seq` first, then the file name.
pub fn precedes(seq_a: u64, name_a: &[u8], seq_b: u64, name_b: &[u8]) -> bool {
    if seq_a != seq_b {
        return seq_a < seq_b;
    }
    less(name_a, name_b)
}

/// [`precedes`] as the comparison `sort_by` takes.
pub fn cmp(a: (u64, &str), b: (u64, &str)) -> Ordering {
    if precedes(a.0, a.1.as_bytes(), b.0, b.1.as_bytes()) {
        Ordering::Less
    } else if precedes(b.0, b.1.as_bytes(), a.0, a.1.as_bytes()) {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

/// One explicit `saw` link: record `by` named record `saw` in its `saw` list (#1818).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Seen {
    pub by: usize,
    pub saw: usize,
}

/// Whether `target` appears exactly once in `seqs` (`Calculus.Union.Alone`, #1818).
pub fn alone(seqs: &[u64], target: u64) -> bool {
    let mut count = 0usize;
    let mut i = 0;
    while i < seqs.len() {
        if seqs[i] == target {
            count += 1;
            if count > 1 {
                return false;
            }
        }
        i += 1;
    }
    count == 1
}

/// Whether an old record `r` (written without `saw`) is taken to have seen
/// record `q` on the whole readable series `seqs` (`Calculus.Union.OldSaw`, #1818):
/// no unreadable receipt file in the gate, `seqs[q] > 0`, `seqs[q] + 1 == seqs[r]`,
/// and `seqs[q]` appears alone in `seqs`.
pub fn old_saw(seqs: &[u64], any_unread: bool, r: usize, q: usize) -> bool {
    if any_unread || r >= seqs.len() || q >= seqs.len() {
        return false;
    }
    let sq = seqs[q];
    let sr = seqs[r];
    sq > 0 && sq < sr && sr - sq == 1 && alone(seqs, sq)
}

/// Whether `edges` contains a `Seen { by: r, saw: q }` link with `r != q`.
pub fn saw_edge(edges: &[Seen], r: usize, q: usize) -> bool {
    if r == q {
        return false;
    }
    let mut i = 0;
    while i < edges.len() {
        if edges[i].by == r && edges[i].saw == q {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether record `q` is a head of the series (`Calculus.Union.Head`, #1818):
/// no other record `r` saw `q`, by explicit `saw` when `has_saw[r]` is true
/// or by `old_saw` on the whole series when `has_saw[r]` is false.
pub fn is_head(seqs: &[u64], has_saw: &[bool], edges: &[Seen], any_unread: bool, q: usize) -> bool {
    if q >= seqs.len() {
        return false;
    }
    let mut r = 0;
    while r < seqs.len() {
        if r != q {
            let explicit = r < has_saw.len() && has_saw[r];
            let seen = if explicit {
                saw_edge(edges, r, q)
            } else {
                old_saw(seqs, any_unread, r, q)
            };
            if seen {
                return false;
            }
        }
        r += 1;
    }
    true
}

/// Which records of the series are heads (`is_head` for each index).
pub fn heads(seqs: &[u64], has_saw: &[bool], edges: &[Seen], any_unread: bool) -> Vec<bool> {
    let mut out = Vec::new();
    let mut q = 0;
    while q < seqs.len() {
        out.push(is_head(seqs, has_saw, edges, any_unread, q));
        q += 1;
    }
    out
}

/// The deciding head among the records that stand (`Calculus.Union.Withheld` /
/// `Granted`, #1818): the standing head with the highest withholding `rank`
/// (0 grants; higher withholds more). Ties on the highest rank pick the later
/// index, never letting a lower-rank grant hide a higher-rank withholding head.
pub fn deciding(heads: &[bool], stands: &[bool], ranks: &[u8]) -> Option<usize> {
    let mut best: Option<usize> = None;
    let mut best_rank: u8 = 0;
    let mut i = 0;
    while i < heads.len() && i < stands.len() && i < ranks.len() {
        if heads[i] && stands[i] {
            let r = ranks[i];
            match best {
                None => {
                    best = Some(i);
                    best_rank = r;
                }
                Some(_) if r >= best_rank => {
                    best = Some(i);
                    best_rank = r;
                }
                Some(_) => {}
            }
        }
        i += 1;
    }
    best
}

#[cfg(test)]
mod tests {
    use super::cmp;

    /// The comparison is the tuple order on `(seq, name)` it replaces.
    #[test]
    fn agrees_with_the_tuple_order() {
        let names = [
            "",
            "a",
            "ab",
            "b",
            "a-20261111T000100Z-1",
            "a-20261111T000100Z-2",
            "é",
            "z",
        ];
        for sa in [0u64, 1, 2, u64::MAX] {
            for sb in [0u64, 1, 2, u64::MAX] {
                for na in names {
                    for nb in names {
                        assert_eq!(
                            cmp((sa, na), (sb, nb)),
                            (sa, na).cmp(&(sb, nb)),
                            "{sa} {na} {sb} {nb}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn causal_heads_and_deciding_never_hide_withholding() {
        use super::{Seen, deciding, heads, old_saw};
        let seqs = [1, 1, 2];
        let has_saw = [true, true, true];
        let edges = [Seen { by: 2, saw: 1 }];
        let h = heads(&seqs, &has_saw, &edges, false);
        assert_eq!(h, [true, false, true]);
        assert_eq!(deciding(&h, &[true, true, true], &[2, 0, 0]), Some(0));
        let seqs2 = [1, 1, 2, 3];
        let has_saw2 = [true, true, true, true];
        let edges2 = [
            Seen { by: 2, saw: 1 },
            Seen { by: 3, saw: 0 },
            Seen { by: 3, saw: 2 },
        ];
        let h2 = heads(&seqs2, &has_saw2, &edges2, false);
        assert_eq!(h2, [false, false, false, true]);
        assert_eq!(
            deciding(&h2, &[true, true, true, true], &[2, 0, 0, 0]),
            Some(3)
        );
        assert_eq!(
            heads(&[1, 2, 3], &[false, false, false], &[], false),
            [false, false, true]
        );
        assert_eq!(
            heads(&[1, 2, 2, 3], &[false, false, false, false], &[], false),
            [false, true, true, true]
        );
        assert!(!old_saw(&[1, 2, 3], true, 1, 0));
        assert_eq!(
            heads(&[1, 2, 3], &[false, false, false], &[], true),
            [true, true, true]
        );
    }
}
