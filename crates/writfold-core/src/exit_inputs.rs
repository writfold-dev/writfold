//! Bind an exit's premise declaration to its own receipt (#429).
//! Intern exact record IDs across both lists and Git blob IDs injectively,
//! reserving zero for missing or malformed values. Never drop bad rows.
//! Parsing, interning and encoding the recovered pairs are caller boundaries.
use alloc::vec::Vec;

/// Only `Invalid` invalidates the observation. Encode `Unknown` as absent
/// bytes, and `Known` as an array (including `[]`), not the interned numbers.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Inputs {
    Invalid,
    Unknown,
    Known(Vec<(usize, usize)>),
}

/// First match only: the join checks distinct keys and exhausts the rows.
fn blob_for(record: usize, rows: &[(usize, usize)]) -> Option<usize> {
    let mut i = 0;
    while i < rows.len() {
        if rows[i].0 == record {
            return Some(rows[i].1);
        }
        i += 1;
    }
    None
}

/// Require an independently known declaration set, even when its exit order
/// was not witnessed. Never infer it from the receipt or use receipt order.
/// Equal lengths and one match per distinct declaration leave no space for
/// duplicate or extra receipt rows. Different records can share a blob.
pub fn exit_inputs(declared: &[usize], order_known: bool, recorded: &[(usize, usize)]) -> Inputs {
    if declared.len() != recorded.len() {
        return Inputs::Invalid;
    }
    let mut pairs = Vec::new();
    let mut i = 0;
    while i < declared.len() {
        let record = declared[i];
        if record == 0 || matches!(blob_for(record, &pairs), Some(_)) {
            return Inputs::Invalid;
        }
        let Some(blob) = blob_for(record, recorded) else {
            return Inputs::Invalid;
        };
        if blob == 0 {
            return Inputs::Invalid;
        }
        pairs.push((record, blob));
        i += 1;
    }
    if order_known {
        Inputs::Known(pairs)
    } else {
        Inputs::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::{Inputs, exit_inputs};

    #[test]
    fn exit_order_not_receipt_order_and_never_a_positional_zip() {
        let rows = [(1, 11), (2, 22), (3, 11)];
        assert_eq!(
            exit_inputs(&[2, 3, 1], true, &rows),
            Inputs::Known(alloc::vec![(2, 22), (3, 11), (1, 11)])
        );
        assert_eq!(
            exit_inputs(&[3, 1, 2], true, &rows),
            Inputs::Known(alloc::vec![(3, 11), (1, 11), (2, 22)])
        );
        assert_eq!(exit_inputs(&[1, 2, 3], false, &rows), Inputs::Unknown);
    }

    #[test]
    fn explicit_zero_is_not_absence() {
        assert_eq!(exit_inputs(&[], true, &[]), Inputs::Known(alloc::vec![]));
        assert_eq!(exit_inputs(&[], false, &[]), Inputs::Unknown);
    }

    #[test]
    fn invalid_even_without_order() {
        for (ids, rows) in [
            (&[][..], &[(1, 11)][..]),
            (&[1], &[]),
            (&[1, 2], &[(1, 11), (3, 33)]),
            (&[1, 2], &[(1, 11), (1, 11)]),
            (&[1, 2], &[(1, 11), (1, 22)]),
            (&[1, 2, 1], &[(1, 11), (2, 22), (3, 33)]),
            (&[1, 1], &[(1, 11), (1, 11)]),
            (&[0], &[(0, 11)]),
            (&[1], &[(1, 0)]),
        ] {
            for known in [false, true] {
                assert_eq!(exit_inputs(ids, known, rows), Inputs::Invalid);
            }
        }
    }
}
