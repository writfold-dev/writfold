//! Guard rules behind `writfold kb hook pre-tool-use` and `stop`: what one
//! rule decides once its requirements have been looked up. Nothing here
//! reads a rule file, a run or a gate; the caller matches the call and
//! gathers one [`Fact`] per requirement.
//!
//! A rule is a guard, not enforcement. A call it does not match passes. A
//! matched call passes only when every requirement is [`Fact::Met`]; an
//! [`Fact::Unknown`] requirement (the KB could not be read after the rule
//! matched) never passes, so a rule cannot be bypassed by breaking the
//! index. The Stop nudge never fires while Claude Code is already
//! continuing because of a stop hook, and fires at most once per session
//! ([`Repeat::Session`]) or once per user turn ([`Repeat::Turn`]).
//!
//! The decisions (`met`, `all_met`, `verdict`, `decide`, `applies`, `combine`, `effect`, `mode_at`,
//! `gates_fact`, `nudge`, `nudge_with`, `stop_join`, `stop_spend`, the call's decision in [`call`]
//! and the facts in [`require`]) are in the Charon `start_from` list,
//! named one by one so the derives and the text conveniences are never
//! translated; `proofs/Writfold/Guard.lean` proves them for every input
//! (docs/writfold/aeneas.md). The tests below enumerate the same
//! properties over small inputs.

pub mod after;
pub mod call;
pub mod checkpoint;
pub mod require;
pub mod rewind;
pub mod stopscope;

/// One requirement, as it stands now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fact {
    Met,
    Unmet,
    /// It could not be evaluated (the KB, a run or a gate was unreadable).
    Unknown,
}

/// What a matched rule does when a requirement is not met.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Deny,
    Ask,
}

impl Action {
    pub fn name(self) -> &'static str {
        match self {
            Action::Deny => "deny",
            Action::Ask => "ask",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "deny" => Some(Action::Deny),
            "ask" => Some(Action::Ask),
            _ => None,
        }
    }
}

/// The outcome for one call.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Decision {
    Pass,
    Deny,
    Ask,
}

/// Whether one fact is met.
pub fn met(fact: Fact) -> bool {
    matches!(fact, Fact::Met)
}

/// Whether every fact is met (true for none).
pub fn all_met(facts: &[Fact]) -> bool {
    let mut i = 0;
    while i < facts.len() {
        if !met(facts[i]) {
            return false;
        }
        i += 1;
    }
    true
}

/// A matched rule's decision once its requirements are judged: `Pass`
/// when they are all met, otherwise the rule's action.
pub fn verdict(met: bool, action: Action) -> Decision {
    if met {
        return Decision::Pass;
    }
    match action {
        Action::Deny => Decision::Deny,
        Action::Ask => Decision::Ask,
    }
}

/// `Pass` iff the rule did not match or every requirement is met;
/// otherwise the rule's action.
pub fn decide(matched: bool, action: Action, facts: &[Fact]) -> Decision {
    if !matched {
        return Decision::Pass;
    }
    verdict(all_met(facts), action)
}

/// Whether a rule judges an event, from what its scope says of it:
/// `included` is whether some entry takes the event, `excluded` whether
/// some `!` entry does. A rule is left out only on a told answer: an
/// [`Fact::Unknown`] on either side keeps it. A rule with no scope key is
/// `applies(Met, Unmet)`.
pub fn applies(included: Fact, excluded: Fact) -> bool {
    !(matches!(included, Fact::Unmet) || matches!(excluded, Fact::Met))
}

/// Several rules' decisions together: a denial wins over a question,
/// which wins over a pass.
pub fn combine(a: Decision, b: Decision) -> Decision {
    if matches!(a, Decision::Deny) || matches!(b, Decision::Deny) {
        return Decision::Deny;
    }
    if matches!(a, Decision::Ask) || matches!(b, Decision::Ask) {
        return Decision::Ask;
    }
    Decision::Pass
}

/// Whether a pre-tool-use rule decides (`Enforce`, the default) or is
/// being tried (`Audit`): judged the same, its decision only logged.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    Enforce,
    Audit,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Enforce => "enforce",
            Mode::Audit => "audit",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "enforce" => Some(Mode::Enforce),
            "audit" => Some(Mode::Audit),
            _ => None,
        }
    }
}

/// The mode a rule has on a given day (RFC 2026-12-19-audit-ends): an audit
/// rule is an audit only through the day it names (`until`) and only when
/// the site can tell the day (`today`); on the day after, or when either is
/// unknown, it enforces. An enforcing rule is untouched by any day. Days
/// are numbers that grow with the calendar (the caller converts); the
/// result is what [`effect`], [`stop_join`] and [`stop_spend`] take.
pub fn mode_at(mode: Mode, until: Option<u32>, today: Option<u32>) -> Mode {
    match mode {
        Mode::Enforce => Mode::Enforce,
        Mode::Audit => match until {
            None => Mode::Enforce,
            Some(last) => match today {
                None => Mode::Enforce,
                Some(day) => {
                    if day <= last {
                        Mode::Audit
                    } else {
                        Mode::Enforce
                    }
                }
            },
        },
    }
}

/// What a decided rule does to the call: an audit rule lets it through,
/// so the log holds what enforcing would have decided.
pub fn effect(mode: Mode, decided: Decision) -> Decision {
    match mode {
        Mode::Enforce => decided,
        Mode::Audit => Decision::Pass,
    }
}

/// How a stop site joins one rule's judgement into what the stop does
/// (#508): `here` is what the rule, judged as an enforcing one, would do
/// (block the turn, or nudge), and `others` what the rules joined so far
/// do. An enforcing rule adds its own; an audit rule adds nothing, so it
/// can neither continue the turn nor change what any other rule does
/// (`stop_audit_never_blocks`, `stop_audit_changes_no_other_rule`).
/// One join serves the block decision and the nudge flag.
pub fn stop_join(mode: Mode, here: bool, others: bool) -> bool {
    match mode {
        Mode::Enforce => others || here,
        Mode::Audit => others,
    }
}

/// The block count after one stop rule that, judged as an enforcing one,
/// blocked (`here`) or did not: an enforcing rule that blocked spends one
/// block of its `limit`; an audit rule spends nothing
/// (`stop_audit_spends_nothing`).
pub fn stop_spend(mode: Mode, here: bool, blocked: usize) -> usize {
    match mode {
        Mode::Enforce => {
            if here && blocked < usize::MAX {
                blocked + 1
            } else {
                blocked
            }
        }
        Mode::Audit => blocked,
    }
}

/// The `gates.met` fact from three counts: the gates the run owes here,
/// how many of those are not met, and how many receipts, statements or
/// definitions are invalid. `Met` only when something is owed and every
/// owed gate is met with nothing invalid: an empty set is not met.
pub fn gates_fact(owed: usize, unmet: usize, invalid: usize) -> Fact {
    if owed > 0 && unmet == 0 && invalid == 0 {
        Fact::Met
    } else {
        Fact::Unmet
    }
}

/// How often a stop rule may nudge.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Repeat {
    /// Once per session (the default).
    Session,
    /// Once per user turn: every stop that is not itself a stop hook's
    /// continuation.
    Turn,
}

impl Repeat {
    pub fn name(self) -> &'static str {
        match self {
            Repeat::Session => "session",
            Repeat::Turn => "turn",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "session" => Some(Repeat::Session),
            "turn" => Some(Repeat::Turn),
            _ => None,
        }
    }
}

/// Whether a stop rule with `repeat` nudges now, given whether this
/// session was already nudged: the session flag holds back only a
/// [`Repeat::Session`] rule. Never while `stop_hook_active` is set, so a
/// [`Repeat::Turn`] rule continues a user turn at most once.
pub fn nudge_with(
    repeat: Repeat,
    stop_hook_active: bool,
    already_nudged: bool,
    facts: &[Fact],
) -> bool {
    nudge(
        stop_hook_active,
        already_nudged && matches!(repeat, Repeat::Session),
        facts,
    )
}

/// Whether a stop rule nudges now: not while Claude Code is already
/// continuing because of a stop hook, at most once per session, and only
/// when some requirement is not met.
pub fn nudge(stop_hook_active: bool, already_nudged: bool, facts: &[Fact]) -> bool {
    !stop_hook_active && !already_nudged && !all_met(facts)
}

#[cfg(test)]
mod tests {
    use super::{
        Action, Decision, Fact, Mode, Repeat, all_met, applies, combine, decide, effect,
        gates_fact, nudge, nudge_with, stop_join, stop_spend,
    };
    use alloc::vec::Vec;

    const FACTS: [Fact; 3] = [Fact::Met, Fact::Unmet, Fact::Unknown];
    const DECISIONS: [Decision; 3] = [Decision::Pass, Decision::Deny, Decision::Ask];

    /// Every list of facts up to length three.
    fn lists() -> Vec<Vec<Fact>> {
        let mut out: Vec<Vec<Fact>> = alloc::vec![Vec::new()];
        let mut frontier = out.clone();
        for _ in 0..3 {
            let mut next = Vec::new();
            for list in &frontier {
                for fact in FACTS {
                    let mut longer = list.clone();
                    longer.push(fact);
                    next.push(longer);
                }
            }
            out.extend(next.iter().cloned());
            frontier = next;
        }
        out
    }

    #[test]
    fn a_rule_is_left_out_only_on_a_told_answer() {
        use Fact::*;
        for inc in [Met, Unmet, Unknown] {
            for exc in [Met, Unmet, Unknown] {
                let out = matches!(inc, Unmet) || matches!(exc, Met);
                assert_eq!(applies(inc, exc), !out);
            }
        }
        assert!(applies(Met, Unmet));
    }

    #[test]
    fn decide_passes_iff_unmatched_or_every_fact_is_met() {
        for facts in lists() {
            let met = facts.iter().all(|f| *f == Fact::Met);
            for action in [Action::Deny, Action::Ask] {
                assert_eq!(decide(false, action, &facts), Decision::Pass);
                let want = match (met, action) {
                    (true, _) => Decision::Pass,
                    (false, Action::Deny) => Decision::Deny,
                    (false, Action::Ask) => Decision::Ask,
                };
                assert_eq!(decide(true, action, &facts), want, "{facts:?}");
                if facts.contains(&Fact::Unknown) {
                    assert_ne!(decide(true, action, &facts), Decision::Pass);
                }
            }
            assert_eq!(all_met(&facts), met);
        }
    }

    #[test]
    fn nudge_only_once_never_while_active_and_only_when_owed() {
        for facts in lists() {
            for active in [false, true] {
                for nudged in [false, true] {
                    let want = !active && !nudged && !facts.iter().all(|f| *f == Fact::Met);
                    assert_eq!(nudge(active, nudged, &facts), want, "{facts:?}");
                }
            }
        }
    }

    #[test]
    fn nudge_with_repeat_never_while_active_and_once_a_session_only_for_session() {
        for facts in lists() {
            let owed = !facts.iter().all(|f| *f == Fact::Met);
            for active in [false, true] {
                for nudged in [false, true] {
                    let session = nudge_with(Repeat::Session, active, nudged, &facts);
                    assert_eq!(session, nudge(active, nudged, &facts), "{facts:?}");
                    let turn = nudge_with(Repeat::Turn, active, nudged, &facts);
                    assert_eq!(turn, !active && owed, "{facts:?}");
                    // A continuation never nudges, whatever the repeat.
                    if active {
                        assert!(!session && !turn);
                    }
                }
            }
        }
        for repeat in [Repeat::Session, Repeat::Turn] {
            assert_eq!(Repeat::parse(repeat.name()), Some(repeat));
        }
        assert_eq!(Repeat::parse("always"), None);
    }

    #[test]
    fn combine_is_the_strictest_and_order_free() {
        let rank = |d: Decision| match d {
            Decision::Pass => 0,
            Decision::Ask => 1,
            Decision::Deny => 2,
        };
        for a in DECISIONS {
            for b in DECISIONS {
                let c = combine(a, b);
                assert_eq!(c, combine(b, a));
                assert_eq!(rank(c), rank(a).max(rank(b)));
            }
        }
    }

    #[test]
    fn gates_are_met_only_when_some_are_owed_and_all_of_them_are_met() {
        for owed in 0..=2 {
            for unmet in 0..=2 {
                for invalid in 0..=2 {
                    let want = match (owed, unmet, invalid) {
                        (0, _, _) => Fact::Unmet,
                        (_, 0, 0) => Fact::Met,
                        _ => Fact::Unmet,
                    };
                    assert_eq!(gates_fact(owed, unmet, invalid), want);
                }
            }
        }
    }

    #[test]
    fn audit_lets_every_decision_through_and_enforce_keeps_it() {
        for decided in DECISIONS {
            assert_eq!(effect(Mode::Enforce, decided), decided);
            assert_eq!(effect(Mode::Audit, decided), Decision::Pass);
        }
        for mode in [Mode::Enforce, Mode::Audit] {
            assert_eq!(Mode::parse(mode.name()), Some(mode));
        }
        assert_eq!(Mode::parse("warn"), None);
    }

    #[test]
    fn an_audit_rule_adds_nothing_to_a_stop_and_spends_nothing() {
        for here in [false, true] {
            for others in [false, true] {
                assert_eq!(stop_join(Mode::Audit, here, others), others);
                assert_eq!(stop_join(Mode::Enforce, here, others), others || here);
            }
            for blocked in [0, 1, 7, usize::MAX] {
                assert_eq!(stop_spend(Mode::Audit, here, blocked), blocked);
                let after = stop_spend(Mode::Enforce, here, blocked);
                assert_eq!(
                    after,
                    if here && blocked < usize::MAX {
                        blocked + 1
                    } else {
                        blocked
                    }
                );
            }
        }
    }

    #[test]
    fn actions_round_trip() {
        for action in [Action::Deny, Action::Ask] {
            assert_eq!(Action::parse(action.name()), Some(action));
        }
        assert_eq!(Action::parse("warn"), None);
    }

    #[test]
    fn an_audit_ends_the_day_after_its_day_and_never_on_a_doubt() {
        use super::mode_at;
        for last in 0..4u32 {
            for day in 0..6u32 {
                let want = if day <= last {
                    Mode::Audit
                } else {
                    Mode::Enforce
                };
                assert_eq!(mode_at(Mode::Audit, Some(last), Some(day)), want);
                assert_eq!(mode_at(Mode::Enforce, Some(last), Some(day)), Mode::Enforce);
            }
            assert_eq!(mode_at(Mode::Audit, Some(last), None), Mode::Enforce);
            assert_eq!(mode_at(Mode::Enforce, Some(last), None), Mode::Enforce);
        }
        for day in [None, Some(0), Some(9)] {
            assert_eq!(mode_at(Mode::Audit, None, day), Mode::Enforce);
            assert_eq!(mode_at(Mode::Enforce, None, day), Mode::Enforce);
        }
    }
}
