//! Native broker evidence (#452). This is a question about an already
//! reconciled inventory, never permission to dispatch a call.
use crate::guard::Fact;

pub mod read;

/// One observation. Keys are positions in the same inspection's table of
/// exact, resolved identities, not provider IDs or truncated digests.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Observation {
    /// Authority alone, without an attempt.
    Grant,
    /// A known refusal before dispatch.
    Denied,
    /// Intent persisted, dispatch not reconciled.
    Pending,
    /// Missing, unreadable or conflicting evidence.
    Gap,
    /// A witnessed adapter start, even if its outcome was lost.
    Started(usize),
}

/// Was this exact attempt started? A positive survives an unrelated gap.
/// A negative needs a resolved query and the entire sealed inventory.
/// The caller retains the original gap positions and explanations.
pub fn called(key: Option<usize>, sealed: bool, rows: &[Observation]) -> Fact {
    let Some(wanted) = key else {
        return Fact::Unknown;
    };
    let mut complete = sealed;
    let mut index = 0;
    while index < rows.len() {
        // Match one copied row: Aeneas needs one expansion for the variant
        // and its key, not two independent reads from the slice.
        let row = rows[index];
        match row {
            Observation::Started(actual) => {
                if actual == wanted {
                    return Fact::Met;
                }
            }
            Observation::Pending | Observation::Gap => complete = false,
            Observation::Grant | Observation::Denied => {}
        }
        index += 1;
    }
    if complete { Fact::Unmet } else { Fact::Unknown }
}

#[cfg(test)]
mod tests {
    use super::{
        Fact,
        Observation::{self, *},
        called,
    };
    use alloc::vec::Vec;

    fn check(rows: &mut Vec<Observation>, left: usize) {
        for key in [None, Some(0), Some(usize::MAX)] {
            for sealed in [false, true] {
                let expected = match key {
                    None => Fact::Unknown,
                    Some(k) if rows.contains(&Started(k)) => Fact::Met,
                    Some(_) if sealed && !rows.contains(&Pending) && !rows.contains(&Gap) => {
                        Fact::Unmet
                    }
                    Some(_) => Fact::Unknown,
                };
                assert_eq!(
                    called(key, sealed, rows),
                    expected,
                    "{key:?} {sealed} {rows:?}"
                );
            }
        }
        if left > 0 {
            for row in [Grant, Denied, Pending, Gap, Started(0), Started(usize::MAX)] {
                rows.push(row);
                check(rows, left - 1);
                assert_eq!(rows.pop(), Some(row));
            }
        }
    }

    #[test]
    fn every_order_through_five_observations() {
        check(&mut Vec::new(), 5);
    }
}
