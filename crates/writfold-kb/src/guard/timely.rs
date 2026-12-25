//! What a hook of the guard answers when its time is over (#1272).
//!
//! A harness ends a hook at its timeout and then lets the call through.
//! So a hook that is still at work then decides nothing, and what a rule
//! refuses passes. The hook therefore answers by a deadline of its own,
//! below the harness's, from what it has by then: [`decision`] says what,
//! with no clock in it.
//!
//! - **The facts were read:** they decide, as they always do.
//! - **A rule matched and its facts were not read in time:** the rule
//!   takes its action, under every posture. It is the decision of a rule
//!   that could not read the KB, for any other reason.
//! - **No rule matched,** or the rules were not matched in time: the call
//!   passes under `open`, also when matching is all that was done.
//!
//! Under `ask` or `deny` an event that was not decided in time never
//! passes: the posture's decision is joined in, as for every event the
//! site cannot decide (#184).
//!
//! The decision belongs with the guard's other decisions in
//! `writfold-core`; it is here until it is moved there with its proof
//! (#1284).
use super::site::Sited;
use writfold_core::guard::{Decision, combine};
use writfold_core::site::{self as core, Basis, Posture};

/// The reason of a rule, or of a covered member of the delivery guard,
/// whose facts were not read before the hook's time was over. It names
/// no way out but to try again: what took the time is not known here.
pub const UNREAD: &str =
    "cannot read the KB (the hook's time was over before the KB was read). Try again";

/// What a hook knows of the rules when it answers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Timely {
    /// The decision was made: what it is.
    Read(Decision),
    /// Rules matched the call and their facts were not read in time:
    /// their actions, joined.
    NotInTime(Decision),
    /// No rule matched the call, or none was matched in time.
    NotMatched,
}

/// The hook's decision from what it knows, under `posture`.
pub fn decision(facts: Timely, posture: Posture) -> Decision {
    let late = core::decide(Basis::Undecided, posture);
    match facts {
        Timely::Read(decided) => decided,
        Timely::NotInTime(actions) => combine(actions, late),
        Timely::NotMatched => late,
    }
}

/// What a hook has of its decision at a moment, as the decision tells it
/// ([`super::site::decide_staged`]).
pub enum Had {
    /// Nothing yet.
    Nothing,
    /// The site file is read: the posture in force.
    Began(Posture),
    /// The rules are matched and no fact is read: the decision with no
    /// fact read, before the posture is joined in.
    Matched(Box<Sited>),
    /// The decision.
    Decided(Box<Sited>),
}

/// The answer of a hook that has `had` when it must answer. `why` says
/// why it must: its time is over, or the decision stopped. Without the
/// site file the posture is the registration's.
pub fn answer(had: Had, registration: Posture, why: String) -> Sited {
    let note = format!("writfold kb hook: {why}\n");
    match had {
        Had::Decided(sited) => *sited,
        Had::Matched(sited) => sited.late(why, &note),
        Had::Began(posture) => Sited::undecided(posture, why, note),
        Had::Nothing => Sited::undecided(registration, why, note),
    }
}

#[cfg(test)]
mod tests {
    use super::{Had, Timely, answer, decision};
    use crate::guard::site::Sited;
    use writfold_core::guard::Decision::{self, Ask, Deny, Pass};
    use writfold_core::site::{Basis, Posture};

    const POSTURES: [Posture; 3] = [Posture::Open, Posture::Ask, Posture::Deny];
    const DECISIONS: [Decision; 3] = [Pass, Ask, Deny];

    fn strictness(d: Decision) -> u8 {
        match d {
            Pass => 0,
            Ask => 1,
            Deny => 2,
        }
    }

    /// The whole table, with no clock: facts read, not read in time, not
    /// matched, under each posture.
    #[test]
    fn the_decision_at_the_deadline_is_a_table() {
        for posture in POSTURES {
            for decided in DECISIONS {
                assert_eq!(decision(Timely::Read(decided), posture), decided);
            }
        }
        // A rule that did not read its facts takes its action.
        assert_eq!(decision(Timely::NotInTime(Ask), Posture::Open), Ask);
        assert_eq!(decision(Timely::NotInTime(Deny), Posture::Open), Deny);
        assert_eq!(decision(Timely::NotInTime(Ask), Posture::Ask), Ask);
        assert_eq!(decision(Timely::NotInTime(Deny), Posture::Ask), Deny);
        assert_eq!(decision(Timely::NotInTime(Ask), Posture::Deny), Deny);
        assert_eq!(decision(Timely::NotInTime(Deny), Posture::Deny), Deny);
        // Rules that only audit decide nothing: the call is as unmatched.
        assert_eq!(decision(Timely::NotInTime(Pass), Posture::Open), Pass);
        assert_eq!(decision(Timely::NotInTime(Pass), Posture::Ask), Ask);
        assert_eq!(decision(Timely::NotInTime(Pass), Posture::Deny), Deny);
        // A call no rule matches passes where undecided events pass.
        assert_eq!(decision(Timely::NotMatched, Posture::Open), Pass);
        assert_eq!(decision(Timely::NotMatched, Posture::Ask), Ask);
        assert_eq!(decision(Timely::NotMatched, Posture::Deny), Deny);
    }

    /// What the table means: time alone never weakens a rule's action,
    /// and never lets an event through under a closed posture.
    #[test]
    fn time_never_weakens_an_action_and_never_passes_a_closed_posture() {
        for posture in POSTURES {
            for actions in DECISIONS {
                let late = decision(Timely::NotInTime(actions), posture);
                assert!(strictness(late) >= strictness(actions));
                assert!(posture == Posture::Open || late != Pass);
            }
            assert!(posture == Posture::Open || decision(Timely::NotMatched, posture) != Pass);
        }
    }

    fn matched(basis: Basis, decided: Decision, posture: Posture) -> Box<Sited> {
        let mut sited = Sited::passed(basis, posture, String::new());
        sited.decision = decided;
        Box::new(sited)
    }

    /// The hook's answer is the table's decision for what it had, with
    /// the reason and the note that say its time was over.
    #[test]
    fn the_answer_is_the_table_for_what_the_hook_had() {
        let why = || "the guard did not decide within 8000 ms".to_owned();
        for posture in POSTURES {
            let closed = posture != Posture::Open;
            for registration in POSTURES {
                // The posture of the site file, once it is read.
                let began = answer(Had::Began(posture), registration, why());
                assert_eq!(began.decision, decision(Timely::NotMatched, posture));
                let nothing = answer(Had::Nothing, registration, why());
                assert_eq!(nothing.decision, decision(Timely::NotMatched, registration));
            }
            for actions in [Ask, Deny] {
                let had = Had::Matched(matched(Basis::Judged(actions), actions, posture));
                let late = answer(had, Posture::Open, why());
                assert_eq!(late.decision, decision(Timely::NotInTime(actions), posture));
                assert_ne!(late.decision, Pass);
                assert!(late.stderr.contains("did not decide within 8000 ms"));
                assert_eq!(
                    late.reasons.len(),
                    usize::from(closed),
                    "{:?}",
                    late.reasons
                );
            }
            for basis in [Basis::NoRules, Basis::NoMatch] {
                let had = Had::Matched(matched(basis, Pass, posture));
                let late = answer(had, Posture::Open, why());
                assert_eq!(late.decision, decision(Timely::NotMatched, posture));
                assert_eq!(late.decision == Pass, !closed);
            }
            for decided in DECISIONS {
                let had = Had::Decided(matched(Basis::Judged(decided), decided, posture));
                assert_eq!(answer(had, Posture::Deny, why()).decision, decided);
            }
        }
    }
}
