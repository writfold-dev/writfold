//! Native broker evidence (#452). This is a question about an already
//! reconciled inventory, never permission to dispatch a call.
use crate::guard::{self, Decision, Fact};
use crate::site::{self, Basis, Posture};

pub mod absent;
pub mod approval;
pub mod asked;
pub mod attempt;
pub mod authority;
pub mod batch;
pub mod budget;
pub mod commit;
pub mod compact;
pub mod fleet;
pub mod goal;
pub mod policy;
pub mod read;
pub mod turn;
// Effect kernels (#455, #456, #468, #478).
pub mod grants;
pub mod instructions;
pub mod mail;
pub mod mode;
pub mod model;
pub mod provider;
pub mod receipt;
pub mod report;
pub mod retry;
pub mod run;
pub mod session;
pub mod splice;
pub mod stopped;
pub mod task;
pub mod tool_root;
pub mod web;

/// Admission of one call of any kind (#464): the six prerequisites of
/// [`read::Authority`], then the delivery site, the rule site and the
/// project's own hooks, each closed (an undecided site denies). A hook can
/// only narrow what Core decided. An approval discharges only an `Ask` for
/// this exact call; the host consumes it once under the writer.
pub fn admit(
    a: &read::Authority,
    hooks: Basis,
    call: Option<usize>,
    approval: Option<usize>,
) -> Decision {
    let Some(key) = call else {
        return Decision::Deny;
    };
    if !guard::all_met(&[
        a.live,
        a.decoded,
        a.granted,
        a.covered,
        a.contained,
        a.active,
    ]) {
        return Decision::Deny;
    }
    let delivery = site::decide(a.delivery, Posture::Deny);
    let rules = site::decide(a.rules, Posture::Deny);
    let own = site::decide(hooks, Posture::Deny);
    let decision = guard::combine(guard::combine(delivery, rules), own);
    if let Decision::Ask = decision
        && let Some(answer) = approval
        && answer == key
    {
        return Decision::Pass;
    }
    decision
}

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
        Basis, Decision, Fact,
        Observation::{self, *},
        admit, called,
        read::{self, Authority},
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

    fn authority(rules: Basis) -> Authority {
        Authority {
            live: Fact::Met,
            decoded: Fact::Met,
            granted: Fact::Met,
            covered: Fact::Met,
            contained: Fact::Met,
            active: Fact::Met,
            delivery: Basis::NoMatch,
            rules,
        }
    }

    const BASES: [Basis; 6] = [
        Basis::NoRules,
        Basis::NoMatch,
        Basis::Judged(Decision::Pass),
        Basis::Judged(Decision::Ask),
        Basis::Judged(Decision::Deny),
        Basis::Undecided,
    ];

    #[test]
    fn a_hook_only_narrows_and_no_hooks_is_a_direct_read() {
        for rules in BASES {
            let a = authority(rules);
            for approval in [None, Some(1), Some(2)] {
                let core = read::admit(&a, Some(1), approval);
                assert_eq!(admit(&a, Basis::NoRules, Some(1), approval), core);
                for hooks in BASES {
                    if admit(&a, hooks, Some(1), approval) == Decision::Pass {
                        assert_eq!(core, Decision::Pass, "{rules:?} {hooks:?}");
                    }
                }
            }
            assert_eq!(admit(&a, Basis::Undecided, Some(1), None), Decision::Deny);
            assert_eq!(admit(&a, Basis::NoRules, None, Some(1)), Decision::Deny);
        }
    }
}
