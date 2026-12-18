//! Core's policy at the harness's sites (#483, #466,
//! `proofs/Calculus/SitePolicy.lean`). Each function here is one decision the
//! harness would otherwise make on its own; it makes none of them.
//!
//! Laws (each a theorem in `Calculus.SitePolicy`, linked in
//! `proofs/Writfold/Conform/SitePolicy.lean`):
//! - `judge_closed`: a harness site judges under a closed posture whatever
//!   the KB's own posture says; `judge_pass_iff`: it passes exactly when
//!   the policy pinned at session start is still the one in force and the
//!   site passed.
//! - `escalate_never_passes`: asking the operator after repeated refusals
//!   never turns a refusal into a pass; `escalate_asks_after`: the same
//!   refusal for something owed is shown `limit` times, then becomes a
//!   question; `deny_rule_never_escalates`: a rule's own deny stays a deny
//!   however often it is shown, so repetition cannot walk an operator past
//!   an absolute rule.
//! - `prerequisite_pass_iff`, `satisfy_needs_unmet`, `satisfy_once`,
//!   `unknown_owed`: a prerequisite passes only when met; the host
//!   satisfies an unmet, satisfiable one at most once per call, and never
//!   one it could not read.
use crate::guard::{self, Decision, Fact};
use crate::site::{self, Basis, Posture};

/// A harness site's decision from Core (#483). `pin` is whether the policy
/// identity pinned at session start is the one in force now (`Unknown`
/// when it could not be read). The KB's posture can only make the site
/// stricter than the harness's closed one, which is already the strictest.
pub fn judge(pin: Fact, kb: Posture, basis: Basis) -> Decision {
    if !guard::met(pin) {
        return Decision::Deny;
    }
    site::decide(basis, site::stricter(Posture::Deny, kb))
}

/// Why a call was refused (#483).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    /// A rule's own deny: absolute, never put to the operator.
    Rule,
    /// Something owed and unmet (a prerequisite, a gate, a checkpoint).
    Owed,
}

/// What the harness shows for a decision on a call already refused
/// `refused` times for the same rule and the same thing owed (#483): the
/// same refusal up to `limit` times, then, only for something owed, a
/// question to the operator. A rule's deny stays a deny. Every other
/// decision is unchanged.
pub fn escalate(decided: Decision, why: Refusal, refused: usize, limit: usize) -> Decision {
    match decided {
        Decision::Deny => match why {
            Refusal::Rule => Decision::Deny,
            Refusal::Owed => {
                if refused < limit {
                    Decision::Deny
                } else {
                    Decision::Ask
                }
            }
        },
        Decision::Ask => Decision::Ask,
        Decision::Pass => Decision::Pass,
    }
}

/// What the host does with one prerequisite of a call (#466).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Prereq {
    /// Met: nothing to do.
    Pass,
    /// The host satisfies it as its own recorded call and refuses this
    /// call once; the model decides again with what it now has.
    SatisfyThenRefuse,
    /// The host satisfies it and judges this call again on the new facts.
    SatisfyThenJudge,
    /// The rule's action, with what is owed and the next command.
    Owed,
}

/// One prerequisite: `fact` as it stands, whether the host can satisfy it
/// itself (load a skill, read a whole file, run a lookup), whether it
/// already did for this call, and whether satisfying it refuses the call
/// once (`once`, the direction RFC's rule) or judges it again at once.
pub fn prerequisite(fact: Fact, satisfiable: bool, satisfied: bool, once: bool) -> Prereq {
    match fact {
        Fact::Met => Prereq::Pass,
        Fact::Unknown => Prereq::Owed,
        Fact::Unmet => {
            if !satisfiable || satisfied {
                Prereq::Owed
            } else if once {
                Prereq::SatisfyThenRefuse
            } else {
                Prereq::SatisfyThenJudge
            }
        }
    }
}

/// One requirement of a rule that refused a call, as far as the host is
/// concerned (#466).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Need {
    /// A skill load the host can do itself: `saw:skill:<id>` of a skill
    /// declared exactly once.
    DeclaredSkill,
    /// Anything else: another requirement, a negated one, an undeclared
    /// or doubtful skill, or a refusing rule with no requirement at all.
    Other,
}

/// One requirement: a skill load whose skill is declared (`Met`) is one the
/// host can load; every other requirement is owed.
pub fn need(skill_load: bool, declared: Fact) -> Need {
    if skill_load {
        match declared {
            Fact::Met => Need::DeclaredSkill,
            Fact::Unmet | Fact::Unknown => Need::Other,
        }
    } else {
        Need::Other
    }
}

/// Whether the host may satisfy a refusal itself rather than pass it on
/// (#466): Core named nothing beyond the rules (`clear`: no delivery
/// denial, no broken file), some requirement is owed, and every one is a
/// declared skill load. The caller gives a refusing rule with no
/// requirement as one `Other`.
pub fn host_satisfiable(clear: bool, needs: &[Need]) -> bool {
    if !clear || needs.is_empty() {
        return false;
    }
    let mut all = true;
    let mut index = 0;
    while index < needs.len() {
        match needs[index] {
            Need::DeclaredSkill => {}
            Need::Other => all = false,
        }
        index += 1;
    }
    all
}

#[cfg(test)]
mod tests {
    use super::{Need, Prereq, Refusal, escalate, host_satisfiable, judge, need, prerequisite};
    use crate::guard::{Decision, Fact};
    use crate::site::{self, Basis, Posture};

    const FACTS: [Fact; 3] = [Fact::Met, Fact::Unmet, Fact::Unknown];
    const DECISIONS: [Decision; 3] = [Decision::Pass, Decision::Deny, Decision::Ask];
    const POSTURES: [Posture; 3] = [Posture::Open, Posture::Ask, Posture::Deny];
    const BASES: [Basis; 6] = [
        Basis::NoRules,
        Basis::NoMatch,
        Basis::Judged(Decision::Pass),
        Basis::Judged(Decision::Ask),
        Basis::Judged(Decision::Deny),
        Basis::Undecided,
    ];

    #[test]
    fn a_site_is_closed_and_needs_its_pin() {
        for pin in FACTS {
            for kb in POSTURES {
                for basis in BASES {
                    let expected = if pin == Fact::Met {
                        site::decide(basis, Posture::Deny)
                    } else {
                        Decision::Deny
                    };
                    assert_eq!(judge(pin, kb, basis), expected, "{pin:?} {kb:?} {basis:?}");
                }
            }
        }
    }

    #[test]
    fn escalation_asks_and_never_passes() {
        for d in DECISIONS {
            for why in [Refusal::Rule, Refusal::Owed] {
                for limit in 0..4 {
                    for refused in 0..5 {
                        let e = escalate(d, why, refused, limit);
                        assert_eq!(e == Decision::Pass, d == Decision::Pass);
                        if d == Decision::Deny && why == Refusal::Owed {
                            assert_eq!(e == Decision::Ask, refused >= limit);
                        } else {
                            assert_eq!(e, d);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_prerequisite_is_satisfied_at_most_once() {
        for fact in FACTS {
            for satisfiable in [false, true] {
                for satisfied in [false, true] {
                    for once in [false, true] {
                        let p = prerequisite(fact, satisfiable, satisfied, once);
                        assert_eq!(p == Prereq::Pass, fact == Fact::Met);
                        let satisfies =
                            matches!(p, Prereq::SatisfyThenRefuse | Prereq::SatisfyThenJudge);
                        assert_eq!(satisfies, fact == Fact::Unmet && satisfiable && !satisfied);
                        if satisfies {
                            assert_eq!(p == Prereq::SatisfyThenRefuse, once);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn only_a_declared_skill_load_is_the_hosts() {
        for f in FACTS {
            assert_eq!(need(false, f), Need::Other);
            let expected = if f == Fact::Met {
                Need::DeclaredSkill
            } else {
                Need::Other
            };
            assert_eq!(need(true, f), expected);
        }
    }

    #[test]
    fn the_host_satisfies_only_skill_loads() {
        // Every list of up to three needs.
        let mut lists: alloc::vec::Vec<alloc::vec::Vec<Need>> = alloc::vec![alloc::vec![]];
        let mut start = 0;
        for _ in 0..3 {
            let end = lists.len();
            for i in start..end {
                for n in [Need::DeclaredSkill, Need::Other] {
                    let mut longer = lists[i].clone();
                    longer.push(n);
                    lists.push(longer);
                }
            }
            start = end;
        }
        for clear in [false, true] {
            for needs in &lists {
                let expected =
                    clear && !needs.is_empty() && needs.iter().all(|n| *n == Need::DeclaredSkill);
                assert_eq!(
                    host_satisfiable(clear, needs),
                    expected,
                    "{clear} {needs:?}"
                );
            }
        }
    }
}
