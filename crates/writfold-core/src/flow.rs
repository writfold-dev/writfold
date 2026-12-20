//! A flow's row compiled to a rule (#710, `docs/rfcs/2026-12-19-flows.md`).
//!
//! A flow row is a guard rule written once, in the format `writfold-flow/1`.
//! [`row_rule`] copies it: the scope keys and the requirements are the
//! row's, the action is a refusal (deny, ask or block), the mode is enforce
//! or an audit with an end, and no actor key is written on a `before` row.
//! It decides nothing: whether the rule applies and what its requirements
//! are is judged by the rules' sites, as for any rule.
//!
//! Keys and requirements are the caller's numbers for the words a row
//! names; reading the file, the lint and the generated text are the
//! caller's.

use crate::guard::{Decision, Fact, Mode, all_met};
use alloc::vec::Vec;

/// Which site a row is judged at.
#[derive(Clone, Copy)]
pub enum Place {
    /// `[[before]]`: a call at `pre-tool-use`.
    Before,
    /// `[[stop]]`: the end of a turn.
    Stop,
}

/// What a `[[before]]` row says of its action.
#[derive(Clone, Copy)]
pub enum Say {
    /// No `action` key: deny.
    Default,
    Deny,
    Ask,
}

/// What a compiled rule does when its requirements are unmet.
#[derive(Clone, Copy)]
pub enum Act {
    Deny,
    Ask,
    /// A stop rule continues the turn.
    Block,
}

/// The rule a row compiles to.
pub struct Rule {
    pub place: Place,
    pub act: Act,
    pub agents: bool,
    pub mode: Mode,
    pub until: Option<u32>,
    pub scope: Vec<u32>,
    pub require: Vec<u32>,
}

fn copied(src: &[u32]) -> Vec<u32> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < src.len() {
        out.push(src[i]);
        i += 1;
    }
    out
}

/// The action a row's place and saying give its rule.
pub fn act_of(place: Place, say: Say) -> Act {
    match place {
        Place::Stop => Act::Block,
        Place::Before => match say {
            Say::Ask => Act::Ask,
            Say::Default => Act::Deny,
            Say::Deny => Act::Deny,
        },
    }
}

/// One row to one rule, or `None` for a row the format refuses: one that
/// owes nothing, a `before` row that names actors, an audit without an end.
/// A row is its place, saying, whether it names actors (`agents`), its
/// scope keys and requirements, and whether it is an audit (`audited`),
/// with `until` its last day when given.
#[allow(clippy::too_many_arguments)]
pub fn row_rule(
    place: Place,
    say: Say,
    agents: bool,
    scope: &[u32],
    require: &[u32],
    audited: bool,
    until: Option<u32>,
) -> Option<Rule> {
    if require.is_empty() {
        return None;
    }
    if matches!(place, Place::Before) && agents {
        return None;
    }
    if audited && matches!(until, None) {
        return None;
    }
    let scope = copied(scope);
    let require = copied(require);
    let mode = if audited { Mode::Audit } else { Mode::Enforce };
    Some(Rule {
        place,
        act: act_of(place, say),
        agents,
        mode,
        until,
        scope,
        require,
    })
}

/// What a rule that matched decides once its requirements are judged:
/// `Pass` when they are all met, otherwise a refusal (a block is a refusal
/// of the turn's end).
pub fn rule_decision(rule: &Rule, matched: bool, facts: &[Fact]) -> Decision {
    if !matched || all_met(facts) {
        return Decision::Pass;
    }
    match rule.act {
        Act::Ask => Decision::Ask,
        Act::Deny => Decision::Deny,
        Act::Block => Decision::Deny,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn must(
        place: Place,
        say: Say,
        agents: bool,
        scope: &[u32],
        require: &[u32],
        audited: bool,
        until: Option<u32>,
    ) -> Rule {
        let got = row_rule(place, say, agents, scope, require, audited, until);
        assert!(got.is_some());
        match got {
            Some(rule) => rule,
            None => Rule {
                place: Place::Stop,
                act: Act::Deny,
                agents: false,
                mode: Mode::Enforce,
                until: None,
                scope: Vec::new(),
                require: Vec::new(),
            },
        }
    }

    #[test]
    fn a_row_is_copied_and_refuses() {
        let r = must(
            Place::Before,
            Say::Default,
            false,
            &[1, 2],
            &[7],
            false,
            None,
        );
        assert!(matches!(r.act, Act::Deny) && matches!(r.mode, Mode::Enforce));
        assert_eq!(
            (r.scope, r.require, r.agents),
            (alloc::vec![1, 2], alloc::vec![7], false)
        );
        let a = must(Place::Before, Say::Ask, false, &[], &[7], false, None);
        assert!(matches!(a.act, Act::Ask));
        let s = must(Place::Stop, Say::Default, false, &[], &[7], false, None);
        assert!(matches!(s.act, Act::Block));
    }

    #[test]
    fn the_format_refuses_what_it_cannot_say() {
        let none = |place, agents, require: &[u32], audited, until| {
            row_rule(place, Say::Default, agents, &[], require, audited, until).is_none()
        };
        assert!(none(Place::Before, false, &[], false, None));
        assert!(none(Place::Before, true, &[1], false, None));
        assert!(none(Place::Before, false, &[1], true, None));
        let audit = must(Place::Before, Say::Default, false, &[], &[1], true, Some(9));
        assert!(matches!(audit.mode, Mode::Audit) && audit.until == Some(9));
        assert!(must(Place::Stop, Say::Default, true, &[], &[1], false, None).agents);
    }

    #[test]
    fn a_compiled_rule_never_passes_on_an_unmet_requirement() {
        for place in [Place::Before, Place::Stop] {
            for say in [Say::Default, Say::Deny, Say::Ask] {
                let rule = must(place, say, false, &[], &[1], false, None);
                assert!(matches!(
                    rule_decision(&rule, true, &[Fact::Unmet]),
                    Decision::Deny | Decision::Ask
                ));
                assert!(matches!(
                    rule_decision(&rule, true, &[Fact::Met]),
                    Decision::Pass
                ));
                assert!(matches!(
                    rule_decision(&rule, false, &[Fact::Unmet]),
                    Decision::Pass
                ));
            }
        }
    }
}
