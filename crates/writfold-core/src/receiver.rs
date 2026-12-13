//! Law P at the receiver (#376, RFC 2026-12-05-receiver-origins): the
//! origins of a verdict's inputs (`proofs/Calculus/Received.lean`).
//!
//! A receiver's verdict has four inputs: the required set, the gates'
//! definitions, the procedure that ran the gates and judged them, and the
//! evidence judged. Each has an [`Origin`]. [`received`] holds only when
//! the gates' verdict holds and every input is approved or the receiver's
//! own. A candidate input or a gate refusal always refuses it. Otherwise
//! an input taken on a caller's word leaves it untold.
//!
//! The caller must establish the origins: the kernel does not authenticate
//! them. Each function is named in the Charon `start_from` list, with its
//! specification in `proofs/Writfold/Receiver.lean` and its link to the law
//! in `Conform/Receiver.lean`.

use crate::guard::Fact;

/// Where one input of a receiver's verdict came from, seen from the
/// receiver.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Origin {
    /// Read at a revision the receiver approved before the candidate existed.
    Approved,
    /// Made by the receiver, in this judgement.
    Own,
    /// Read from, or made by, the judged party.
    Candidate,
    /// Taken on a caller's word.
    Given,
}

/// The origins of a receiver's four inputs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Origins {
    /// Which gates are required.
    pub required: Origin,
    /// What each required gate runs.
    pub definitions: Origin,
    /// What ran the gates and judged their results.
    pub procedure: Origin,
    /// The receipts judged.
    pub evidence: Origin,
}

/// What one input's origin says of the verdict: approved and own hold, a
/// candidate's refuses, a given one cannot be told.
pub fn origin_fact(origin: Origin) -> Fact {
    match origin {
        Origin::Approved => Fact::Met,
        Origin::Own => Fact::Met,
        Origin::Candidate => Fact::Unmet,
        Origin::Given => Fact::Unknown,
    }
}

/// Both hold: a refusal wins, then a doubt.
pub fn both_facts(a: Fact, b: Fact) -> Fact {
    if matches!(a, Fact::Unmet) || matches!(b, Fact::Unmet) {
        Fact::Unmet
    } else if matches!(a, Fact::Unknown) || matches!(b, Fact::Unknown) {
        Fact::Unknown
    } else {
        Fact::Met
    }
}

/// The received verdict: the gates' `verdict`, only over inputs that are
/// all approved or the receiver's own.
pub fn received(origins: Origins, verdict: Fact) -> Fact {
    let policy = both_facts(
        origin_fact(origins.required),
        origin_fact(origins.definitions),
    );
    let judged = both_facts(
        origin_fact(origins.procedure),
        origin_fact(origins.evidence),
    );
    both_facts(both_facts(policy, judged), verdict)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Origin; 4] = [
        Origin::Approved,
        Origin::Own,
        Origin::Candidate,
        Origin::Given,
    ];

    fn each(f: impl Fn(Origins)) {
        for required in ALL {
            for definitions in ALL {
                for procedure in ALL {
                    for evidence in ALL {
                        f(Origins {
                            required,
                            definitions,
                            procedure,
                            evidence,
                        });
                    }
                }
            }
        }
    }

    fn inputs(o: Origins) -> [Origin; 4] {
        [o.required, o.definitions, o.procedure, o.evidence]
    }

    #[test]
    fn received_for_every_origin_and_verdict() {
        each(|o| {
            for verdict in [Fact::Met, Fact::Unmet, Fact::Unknown] {
                let fields = inputs(o);
                let expected = if verdict == Fact::Unmet || fields.contains(&Origin::Candidate) {
                    Fact::Unmet
                } else if fields.contains(&Origin::Given) {
                    Fact::Unknown
                } else {
                    verdict
                };
                assert_eq!(received(o, verdict), expected, "{o:?} {verdict:?}");
            }
        });
    }

    #[test]
    fn the_three_recipes_on_paper() {
        use Origin::*;
        let hook = Origins {
            required: Approved,
            definitions: Approved,
            procedure: Own,
            evidence: Own,
        };
        assert_eq!(received(hook, Fact::Met), Fact::Met);
        let forge = Origins {
            procedure: Candidate,
            ..hook
        };
        assert_eq!(received(forge, Fact::Met), Fact::Unmet);
        let check = Origins {
            required: Given,
            definitions: Given,
            procedure: Given,
            evidence: Given,
        };
        assert_eq!(received(check, Fact::Met), Fact::Unknown);
    }
}
