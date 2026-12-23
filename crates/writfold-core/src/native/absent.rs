//! A sitting with no operator (#1071,
//! `docs/rfcs/2026-12-23-driven-by-a-program.md`): whether it starts, which
//! session it may go on with, what a session approval is worth in it and
//! where a question goes. Nothing here is wired yet. The host reads the
//! journal, the environment, the locks and the operator's file; these
//! kernels decide.
//!
//! Laws (each a theorem in `Calculus.Absent`, linked by `*_implements`):
//! - `continues_only_its_own`: a start that goes on with a session finds one
//!   no person sat at.
//! - `never_nested`, `write_needs_alone`, `plan_needs_word`: each finding
//!   alone refuses.
//! - `plain_start_passes`: nothing found and nothing asked starts.
//! - `first_reason_stable`: the reason is the first that holds, in the order
//!   of [`Why`].
//! - `program_only_when_said`: a journal is a program's only when its first
//!   mark says so and no later one says a person sat there.
//! - `a_person_stays`: once a person sat, no line takes it back, so no
//!   program goes on with the session.
//! - `no_operator_no_allowance`, `programs_yes_never_counts`,
//!   `approval_counts_iff`: a session approval counts exactly when an
//!   operator sits now and it was not a program that gave it.
//! - `bare_resume_stays_on_its_side`: a `--resume` with no ID picks only a
//!   session of its own side.
//! - `operator_is_asked`, `hand_needs_absence`, `hand_raises_nothing`: a
//!   question is put to an operator who is there, handed only to a calling
//!   program, and a handed one is never put.

/// What a journal says of who sat at its session.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sat {
    /// Nothing is said yet.
    Unsaid,
    /// Programs only.
    Program,
    /// A person, or nobody can tell.
    Person,
}

/// One line of a journal, as far as this matters.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Journaled {
    /// A sitting with no operator says it began.
    Program,
    /// A sitting at a terminal says it began.
    Person,
    /// Anything else that happened.
    Other,
}

/// What the journal says after `line`. Start from [`Sat::Unsaid`]. What
/// happened before any sitting said who it was counts as a person's.
pub fn seat(before: Sat, line: Journaled) -> Sat {
    match before {
        Sat::Person => Sat::Person,
        Sat::Program => match line {
            Journaled::Person => Sat::Person,
            Journaled::Program | Journaled::Other => Sat::Program,
        },
        Sat::Unsaid => match line {
            Journaled::Program => Sat::Program,
            Journaled::Person | Journaled::Other => Sat::Person,
        },
    }
}

/// Whether the session counts as one a person had.
pub fn had_operator(sat: Sat) -> bool {
    match sat {
        Sat::Program => false,
        Sat::Unsaid | Sat::Person => true,
    }
}

/// What an invocation with no operator asks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Asked {
    pub write: bool,
    /// It goes on with a session that exists.
    pub resume: bool,
}

/// What the host found.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Found {
    pub had_operator: bool,
    /// It was started from inside a session's command.
    pub nested: bool,
    /// Another session of this work tree is open.
    pub others_open: bool,
    /// The sign-in is a plan's.
    pub plan: bool,
    /// The operator's own file allows the plan.
    pub plan_allowed: bool,
}

/// Why a sitting does not start, in the order the reasons are looked at.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Why {
    HadOperator,
    Nested,
    NotAlone,
    PlanNotAllowed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Start {
    Go,
    Refuse(Why),
}

/// Whether a sitting with no operator starts.
pub fn start(asked: Asked, found: Found) -> Start {
    if asked.resume && found.had_operator {
        Start::Refuse(Why::HadOperator)
    } else if found.nested {
        Start::Refuse(Why::Nested)
    } else if asked.write && found.others_open {
        Start::Refuse(Why::NotAlone)
    } else if found.plan && !found.plan_allowed {
        Start::Refuse(Why::PlanNotAllowed)
    } else {
        Start::Go
    }
}

/// Who gave a yes the journal holds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Giver {
    Person,
    /// Answered from a program's side: it was for that one call.
    Program,
    /// The line does not say: it is from before the mark, so a person's.
    Unsaid,
}

/// Whether a session approval the journal holds counts in this sitting: an
/// operator sits now, and it was not a program that gave it.
pub fn counts(operator: bool, giver: Giver) -> bool {
    match giver {
        Giver::Person | Giver::Unsaid => operator,
        Giver::Program => false,
    }
}

/// Whether a `--resume` with no ID may pick a session: a person picks a
/// person's, a program a program's.
pub fn picks(operator: bool, sat: Sat) -> bool {
    operator == had_operator(sat)
}

/// Where a question the model asks goes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Goes {
    /// To the operator's queue.
    Put,
    /// The turn ends and the calling program gets it.
    Hand,
    /// Answered at once: there is nobody.
    Unanswered,
}

/// `driven` is whether a calling program started the sitting.
pub fn question(operator: bool, driven: bool) -> Goes {
    if operator {
        Goes::Put
    } else if driven {
        Goes::Hand
    } else {
        Goes::Unanswered
    }
}
