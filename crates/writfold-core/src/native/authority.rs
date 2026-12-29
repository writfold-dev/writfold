//! One authority (#1291, `proofs/Calculus/Authority.lean`,
//! `docs/rfcs/2026-12-24-one-authority.md`): everything that was said about
//! what a session may do, as one list of statements, and one decision over
//! it. A mode, a file, a rule, an answer and a child's missing rights are
//! all statements. The host classifies an effect and reads the files;
//! nothing here is wired yet.
//!
//! A statement's fields are private, so the constructors here are the only
//! makers: a project's file cannot hold, a file's or a session's hold stops
//! short of what is guarded, and only the operator's words can widen.
//!
//! The order of strength: a `no` over everything; then a hold by an answer
//! or by mode open; then a question; then a hold by a file or by a mode's
//! default; then nothing said, which asks.
//!
//! Laws (each a theorem in `Calculus.Authority`, linked by
//! `*_implements`):
//! - `no_dominates`, `reserved_always_denied`: a `no` that covers an effect
//!   refuses it, whatever else was said.
//! - `open_refuses_only_by_no`: in open nothing asks, and only a `no`
//!   refuses.
//! - `attenuate_narrows`, `attenuate_trans`: a child's missing rights only
//!   take away.
//! - `lacking_is_denied`, `lent_is_asked`, `lent_only_by_answer`: what a
//!   child lacks it is refused, except that outside open a right it may be
//!   lent is asked about, and only an answer passes it.
//! - `confirm_asks_before_a_change`, `write_beyond_is_reach_and_change`:
//!   confirm asks before a write beyond the tree as before one in it.
//! - `project_only_narrows`: a project's statements only take away.
//! - `only_operator_widens`: what a decision would be stricter without is a
//!   hold by the operator's own file, an answer or a mode. Who may produce
//!   those three is `mode::switch`'s asker and the host's reading of the
//!   operator's own file and answers.
//! - `mode_monotone`: a looser mode never decides more strictly.
//! - `held_names_its_grant`: a pass or a refusal names a statement that says
//!   it.
//! - `guarded_needs_answer_or_open`: what is guarded passes only in open or
//!   by the answer to that very call.
//! - `free_only_without_no`, `child_free_needs_all`, `open_runs_free`,
//!   `reserved_never_contains`: a run goes past the sandbox only when no
//!   `no` could speak of anything it might do there.
//! - `again_is_exact`, `again_made`: a session yes to a run past the sandbox
//!   answers only the very run that was shown, as an answer for its call.
//! - `cover_is_prefix`, `compound_never_covered`, `session_never_guarded`:
//!   what a statement under words covers begins with them, and no session
//!   answer by words covers anything guarded.
//! - `would_never_asks`, `no_operator_never_asks`: what a call would also
//!   use puts no question, and with no operator nothing does.
use super::approval::Mode;
use super::grants;
use alloc::vec::Vec;

mod decide;
pub use decide::{Decided, Named, Permitted, covers, decide, permit, strength};
mod again;
mod answer;
mod binds;
mod child;
mod free;
pub use again::{Bind, Run, again, same_run};
pub use answer::{answer, answer_whole};
pub use binds::{NoStart, Start, binds};
pub use child::attenuate;
pub use free::{bars, free_run, might};

/// What a call does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Act {
    Read,
    Write,
    Run,
    /// A command's network.
    Reach,
    /// One page read by the web tool.
    Fetch,
    /// The project's content going to a provider that is not the session's.
    Send,
    Commit,
    Push,
    Publish,
    Deliver,
    Report,
    Kb,
    Gate,
    Plan,
    Skill,
    Spawn,
    Mail,
    Ask,
}

/// Where its target lies, as the host read it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum At {
    /// In the work tree.
    Tree,
    /// `.git`, the KB or `.writfold/`.
    Reserved,
    /// Outside the work tree or the sandbox.
    Beyond,
    /// A default or protected branch, a forced push.
    Guarded,
}

/// How far an effect reaches, from the nearest to the farthest.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Far {
    Within,
    Change,
    Commit,
    Beyond,
    Guarded,
    Reserved,
}

/// A far's place in that order.
pub fn rank(far: Far) -> u8 {
    match far {
        Far::Within => 0,
        Far::Change => 1,
        Far::Commit => 2,
        Far::Beyond => 3,
        Far::Guarded => 4,
        Far::Reserved => 5,
    }
}

/// How far an act on a target at `at` reaches.
pub fn far(act: Act, at: At) -> Far {
    match (act, at) {
        (Act::Read, At::Reserved) => Far::Within,
        (Act::Write | Act::Run, At::Reserved) => Far::Reserved,
        (_, At::Guarded) => Far::Guarded,
        (Act::Publish | Act::Push | Act::Reach | Act::Fetch | Act::Send | Act::Deliver, _) => {
            Far::Beyond
        }
        (_, At::Beyond) => Far::Beyond,
        (Act::Commit, At::Tree | At::Reserved) => Far::Commit,
        (Act::Write, At::Tree) => Far::Change,
        (
            Act::Read
            | Act::Run
            | Act::Report
            | Act::Kb
            | Act::Gate
            | Act::Plan
            | Act::Skill
            | Act::Spawn
            | Act::Mail
            | Act::Ask,
            At::Tree | At::Reserved,
        ) => Far::Within,
    }
}

/// An act's number, the same for the same act and for no other.
pub fn number(act: Act) -> u8 {
    match act {
        Act::Read => 0,
        Act::Write => 1,
        Act::Run => 2,
        Act::Reach => 3,
        Act::Commit => 4,
        Act::Push => 5,
        Act::Publish => 6,
        Act::Deliver => 7,
        Act::Report => 8,
        Act::Kb => 9,
        Act::Gate => 10,
        Act::Plan => 11,
        Act::Skill => 12,
        Act::Spawn => 13,
        Act::Mail => 14,
        Act::Ask => 15,
        Act::Fetch => 16,
        Act::Send => 17,
    }
}

/// The act an agent's grant is about.
pub fn act_of(effect: grants::Effect) -> Act {
    match effect {
        grants::Effect::Read => Act::Read,
        grants::Effect::Write => Act::Write,
        grants::Effect::Shell => Act::Run,
        grants::Effect::Network => Act::Reach,
        grants::Effect::Kb => Act::Kb,
        grants::Effect::Gate => Act::Gate,
        grants::Effect::Plan => Act::Plan,
        grants::Effect::Skill => Act::Skill,
        grants::Effect::Spawn => Act::Spawn,
        grants::Effect::Mail => Act::Mail,
        grants::Effect::Deliver => Act::Deliver,
        grants::Effect::Publish => Act::Publish,
        grants::Effect::Commit => Act::Commit,
        grants::Effect::Ask => Act::Ask,
    }
}

/// One thing a call does, to one target.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Effect {
    pub act: Act,
    pub at: At,
    /// The target's words or path components, interned.
    pub name: Vec<u64>,
    /// The call's number.
    pub call: u64,
}

/// Which targets a statement is about.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Name {
    Any,
    /// Those whose name begins with these whole words; none with no word.
    Under(Vec<u64>),
    /// Those whose name lies under none of these.
    But(Vec<Vec<u64>>),
}

/// Which effects a statement is about: its act, or every act, between two
/// fars, its targets, and the one call it is restricted to, if it is.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Scope {
    pub act: Option<Act>,
    pub lo: Far,
    pub hi: Far,
    pub name: Name,
    pub call: Option<u64>,
}

/// What is said.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Word {
    No,
    Ask,
    Hold,
}

/// Who said it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum By {
    Rule(u64),
    OwnFile,
    Project,
    Parent,
    Reserved,
    Mode(Mode),
    Answer(u64),
    NoOperator,
    Nobody,
}

/// One statement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Said {
    word: Word,
    by: By,
    scope: Scope,
}

impl Said {
    pub fn word(&self) -> Word {
        self.word
    }

    pub fn by(&self) -> By {
        self.by
    }

    pub fn scope(&self) -> &Scope {
        &self.scope
    }
}

/// `scope`, reaching no farther than `most`.
fn clip(scope: Scope, most: Far) -> Scope {
    let hi = if rank(scope.hi) > rank(most) {
        most
    } else {
        scope.hi
    };
    Scope { hi, ..scope }
}

/// Every target, between two fars.
fn across(act: Option<Act>, lo: Far, hi: Far) -> Scope {
    Scope {
        act,
        lo,
        hi,
        name: Name::Any,
        call: None,
    }
}

/// The operator's own file: any word, and a hold that stops short of what
/// is guarded.
pub fn own_file(word: Word, scope: Scope) -> Said {
    let scope = match word {
        Word::Hold => clip(scope, Far::Beyond),
        Word::No | Word::Ask => scope,
    };
    Said {
        word,
        by: By::OwnFile,
        scope,
    }
}

/// A project's file: it cannot hold.
pub fn project(word: Word, scope: Scope) -> Option<Said> {
    match word {
        Word::Hold => None,
        Word::No | Word::Ask => Some(Said {
            word,
            by: By::Project,
            scope,
        }),
    }
}

/// What a rule said of one call: a refusal or a question.
pub fn rule(id: u64, deny: bool, call: u64) -> Said {
    Said {
        word: if deny { Word::No } else { Word::Ask },
        by: By::Rule(id),
        scope: Scope {
            act: None,
            lo: Far::Within,
            hi: Far::Reserved,
            name: Name::Any,
            call: Some(call),
        },
    }
}

/// No writer of a session changes a reserved place.
pub fn reserved() -> Said {
    Said {
        word: Word::No,
        by: By::Reserved,
        scope: across(None, Far::Reserved, Far::Reserved),
    }
}

/// What a mode holds by itself, and what confirm asks about.
pub fn mode(mode: Mode) -> Vec<Said> {
    let hi = match mode {
        Mode::Confirm => Far::Within,
        Mode::Auto => Far::Change,
        Mode::Flow => Far::Commit,
        Mode::Open => Far::Guarded,
    };
    let mut said = Vec::new();
    said.push(Said {
        word: Word::Hold,
        by: By::Mode(mode),
        scope: across(None, Far::Within, hi),
    });
    match mode {
        Mode::Confirm => {
            said.push(Said {
                word: Word::Ask,
                by: By::Mode(mode),
                scope: across(None, Far::Change, Far::Commit),
            });
            // A write beyond the tree is a change too, one farther off.
            said.push(Said {
                word: Word::Ask,
                by: By::Mode(mode),
                scope: across(Some(Act::Write), Far::Beyond, Far::Beyond),
            });
        }
        Mode::Auto | Mode::Flow | Mode::Open => {}
    }
    said
}

#[cfg(test)]
mod tests;
