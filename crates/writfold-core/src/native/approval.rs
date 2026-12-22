//! What proceeds, what asks, and what an operator's answer can do (#544,
//! `proofs/Calculus/Approval.lean`, `docs/rfcs/2026-12-18-operator-decisions.md`).
//! Nothing here is wired yet: the host reads a call's effects, the mode and
//! the project file, and these kernels decide.
//!
//! Laws (each a theorem in `Calculus.Approval`, linked by `*_implements`):
//! - `auto_is_standing`: in auto mode an effect keeps its declared standing.
//! - `mode_never_loosens`: a mode can only add questions.
//! - `confirm_asks_commit`: confirm mode asks about a held commit.
//! - `outside_always_asks`: `outside` is never held, whatever is declared.
//! - `rule_deny_stays`: no standing and no mode changes a rule's deny.
//! - `need_pass_iff`: a call passes exactly when its site passed and every
//!   effect it needs is held.
//! - `project_never_widens`: whatever a project file says, the effective
//!   standing is at least as strict as the operator's, and a project file
//!   cannot declare `held` (`project_cannot_hold`).
//! - `no_operator_never_asks`: with no operator a question is a deny.
//! - `approval_never_lifts_deny`, `pass_needs_answer`: an answer passes only
//!   an `ask`, and only when it is `once` or `session`.
//! - `compound_never_covered`, `cover_is_prefix`, `cover_same_reach`,
//!   `cover_includes_its_call`, `empty_covers_nothing`: what a session
//!   approval covers.
//! - `approval_meets_nothing`, `passed_owed_not_settled`: an owed step the
//!   operator allowed once stays owed until its rule passes by itself.
use crate::guard::{Decision, combine};

/// How much the operator is asked.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    /// Declared standings only, plus the one question `outside` always asks.
    Auto,
    /// Also ask before a change inside the sandbox, and before a commit.
    Confirm,
}

/// What a call's effect touches.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Class {
    /// Reading.
    Observe,
    /// Changing the work tree inside the sandbox.
    Change,
    /// One local commit, made by the host (#852).
    Commit,
    /// Anything further that stays contained, such as the network.
    Reach,
    /// Anything outside the sandbox.
    Outside,
}

/// An effect's standing: held, to be asked about, or off.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Standing {
    Held,
    Ask,
    Off,
}

/// What the operator said to a question.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Answer {
    /// Allow this call.
    Once,
    /// Allow this call and its kind for the session.
    Session,
    /// Refuse (a dismissal is a refusal).
    Refuse,
}

/// How far a call reaches beyond the sandbox.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reach {
    Network,
    Outside,
}

/// The effective standing: a mode may add a question, never remove one.
pub fn standing(mode: Mode, class: Class, declared: Standing) -> Standing {
    match (class, mode, declared) {
        (Class::Outside, _, Standing::Held) => Standing::Ask,
        (Class::Change | Class::Commit, Mode::Confirm, Standing::Held) => Standing::Ask,
        _ => declared,
    }
}

/// The standing of an effect when a project file and the operator each
/// say one: the stricter of the two, so a repository can only narrow what
/// the operator allows. A project that says nothing counts as `Held`, the
/// loosest, and changes nothing.
pub fn effective(project: Standing, operator: Standing) -> Standing {
    match (project, operator) {
        (Standing::Off, _) => Standing::Off,
        (_, Standing::Off) => Standing::Off,
        (Standing::Ask, _) => Standing::Ask,
        (_, Standing::Ask) => Standing::Ask,
        (Standing::Held, Standing::Held) => Standing::Held,
    }
}

/// Whether a project file may declare this standing: it can set `ask` or
/// `off`, never `held`. A file that says `held` is refused at session
/// start, not ignored.
pub fn project_ok(declared: Standing) -> bool {
    !matches!(declared, Standing::Held)
}

/// What a standing decides.
pub fn decision(s: Standing) -> Decision {
    match s {
        Standing::Held => Decision::Pass,
        Standing::Ask => Decision::Ask,
        Standing::Off => Decision::Deny,
    }
}

/// What a call needs: the site's decision joined with every effect's
/// standing; with no operator present a question is a deny.
pub fn need(site: Decision, stands: &[Standing], present: bool) -> Decision {
    let mut d = site;
    let mut index = 0;
    while index < stands.len() {
        d = combine(d, decision(stands[index]));
        index += 1;
    }
    match d {
        Decision::Ask if !present => Decision::Deny,
        Decision::Pass | Decision::Ask | Decision::Deny => d,
    }
}

/// What an answer does to a decision: only an `ask` is ever passed, and
/// only by `once` or `session`.
pub fn settle(d: Decision, answer: Option<Answer>) -> Decision {
    match d {
        Decision::Deny => Decision::Deny,
        Decision::Pass => Decision::Pass,
        Decision::Ask => match answer {
            Some(Answer::Once | Answer::Session) => Decision::Pass,
            Some(Answer::Refuse) => Decision::Deny,
            None => Decision::Ask,
        },
    }
}

/// Whether `words` are the first words of `argv`, word for word.
fn prefix(words: &[u64], argv: &[u64]) -> bool {
    if words.len() > argv.len() {
        return false;
    }
    let mut same = true;
    let mut index = 0;
    while index < words.len() {
        if words[index] != argv[index] {
            same = false;
        }
        index += 1;
    }
    same
}

/// Whether a session approval (held for the reach `granted` and these `words`)
/// covers a call of reach `call` whose command is `argv`, or is not one
/// plain argv (`None`).
pub fn covers(granted: Reach, words: &[u64], call: Reach, argv: Option<&[u64]>) -> bool {
    let Some(argv) = argv else {
        return false;
    };
    if words.is_empty() {
        return false;
    }
    let same = match (granted, call) {
        (Reach::Network, Reach::Network) | (Reach::Outside, Reach::Outside) => true,
        (Reach::Network, Reach::Outside) | (Reach::Outside, Reach::Network) => false,
    };
    same && prefix(words, argv)
}

/// Whether an answer leaves the rule's requirement met. It never does: an
/// answer records no witness.
pub fn met_after(met: bool, answer: Option<Answer>) -> bool {
    match answer {
        None | Some(Answer::Once | Answer::Session | Answer::Refuse) => met,
    }
}

/// An owed step of a turn: what a rule still requires before the turn may
/// settle (the stop site's bound applies as before).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Owed {
    /// Nothing is owed.
    Clear,
    /// The rule refused and its requirement is not met.
    Owing,
    /// The operator allowed the call once, and the requirement is still not met.
    Passed,
}

/// What an answer does to an owed step: an approval turns `Owing` into
/// `Passed` and never into `Clear`.
pub fn approve(step: Owed, answer: Option<Answer>) -> Owed {
    match (step, answer) {
        (Owed::Owing, Some(Answer::Once | Answer::Session)) => Owed::Passed,
        _ => step,
    }
}

/// The step after its rule is judged again with no approval: only being met
/// clears it.
pub fn renew(step: Owed, met: bool) -> Owed {
    match step {
        Owed::Clear => Owed::Clear,
        Owed::Owing | Owed::Passed => {
            if met {
                Owed::Clear
            } else {
                step
            }
        }
    }
}

/// Whether an owed step lets the turn settle: only a cleared one.
pub fn settled(step: Owed) -> bool {
    match step {
        Owed::Clear => true,
        Owed::Owing | Owed::Passed => false,
    }
}

#[cfg(test)]
mod tests;
