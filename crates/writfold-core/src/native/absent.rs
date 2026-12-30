//! A sitting with no operator (#1071, #1081, #1084,
//! `docs/rfcs/2026-12-23-driven-by-a-program.md`,
//! `docs/rfcs/2026-12-23-sitting-mail.md`): whether it starts, which
//! session it may go on with, what a session approval is worth in it,
//! where a question goes, which lines it takes from its inbox
//! (`"writfold-inbox/1"`), and how long a permission request waits.
//!
//! `had_operator` reads whether a sitting of this session ran at a terminal.
//! An answer that came through `approvals` or `answer` does not count as
//! having had an operator, because `absent_never_session` (`native::relay`)
//! leaves nothing of it for a later sitting.
//!
//! Laws (each a theorem in `Calculus.Absent`, linked by `*_implements`):
//! - `continues_only_its_own`: a start that goes on with a session finds one
//!   no sitting of which ran at a terminal.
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
//! - `takes_only_its_own`, `outside_never_taken`, `seen_never_again`,
//!   `unfit_never_taken`, `fit_line_taken`, `first_skip_stable`: a driven
//!   sitting takes an inbox line only when the session is its own, the line
//!   lies inside the sitting, its ID has not been seen, and it fits; skip
//!   reasons follow the order of [`SkipWhy`].
//! - `unset_never_waits`, `absent_wait_bounded`, `present_wait_unchanged`:
//!   with no operator and no configured wait, nothing waits; any configured
//!   absent wait is clamped to 1..=3,600 seconds; with an operator present,
//!   the wait is unchanged.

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

/// Whether the session counts as one whose sitting ran at a terminal.
/// An answer through `approvals` or `answer` does not count, by
/// `Calculus.Relay.absent_never_session`.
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

/// What the host found about one line of a driven sitting's inbox (#1081).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LineFound {
    /// The session is driven and no sitting of it ran at a terminal.
    pub own: bool,
    /// The line lies after the running sitting's `opened` line and before its `closed` line.
    pub inside: bool,
    /// The line's ID is already in the journal.
    pub seen: bool,
}

/// Why an inbox line is skipped, in the order the reasons are looked at (#1081).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SkipWhy {
    NotOwn,
    Outside,
    Seen,
    Unfit,
}

/// Whether a driven sitting takes a line from its inbox (#1081).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Taken {
    Take,
    Skip(SkipWhy),
}

/// Whether a driven sitting takes a line from its inbox (`"writfold-inbox/1"`, #1081).
/// `fits` is whether the line is one whole line within the bound that parses.
pub fn takes(fits: bool, found: LineFound) -> Taken {
    if !found.own {
        Taken::Skip(SkipWhy::NotOwn)
    } else if !found.inside {
        Taken::Skip(SkipWhy::Outside)
    } else if found.seen {
        Taken::Skip(SkipWhy::Seen)
    } else if !fits {
        Taken::Skip(SkipWhy::Unfit)
    } else {
        Taken::Take
    }
}

/// How long a permission request waits in seconds (#1084).
/// With an operator present, returns the operator's `[ask] wait_s` unchanged.
/// With no operator, `None` stays `None` (refused at once) and any configured
/// wait is clamped to `1..=3_600` seconds.
#[expect(
    clippy::manual_clamp,
    reason = "pure comparison without Ord::clamp panic branch for Aeneas extraction"
)]
pub fn waits(present: bool, wait: Option<u64>) -> Option<u64> {
    if present {
        wait
    } else {
        match wait {
            None => None,
            Some(secs) => {
                let bounded = if secs < 1 {
                    1
                } else if secs > 3_600 {
                    3_600
                } else {
                    secs
                };
                Some(bounded)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_obeys_order_and_accepts_fit_line() {
        assert_eq!(
            takes(
                true,
                LineFound {
                    own: true,
                    inside: true,
                    seen: false,
                }
            ),
            Taken::Take
        );
        assert_eq!(
            takes(
                false,
                LineFound {
                    own: false,
                    inside: false,
                    seen: true,
                }
            ),
            Taken::Skip(SkipWhy::NotOwn)
        );
        assert_eq!(
            takes(
                false,
                LineFound {
                    own: true,
                    inside: false,
                    seen: true,
                }
            ),
            Taken::Skip(SkipWhy::Outside)
        );
        assert_eq!(
            takes(
                false,
                LineFound {
                    own: true,
                    inside: true,
                    seen: true,
                }
            ),
            Taken::Skip(SkipWhy::Seen)
        );
        assert_eq!(
            takes(
                false,
                LineFound {
                    own: true,
                    inside: true,
                    seen: false,
                }
            ),
            Taken::Skip(SkipWhy::Unfit)
        );
    }

    #[test]
    fn waits_bounds_absent_and_keeps_present() {
        assert_eq!(waits(false, None), None);
        assert_eq!(waits(false, Some(0)), Some(1));
        assert_eq!(waits(false, Some(600)), Some(600));
        assert_eq!(waits(false, Some(9_999)), Some(3_600));
        assert_eq!(waits(true, None), None);
        assert_eq!(waits(true, Some(0)), Some(0));
        assert_eq!(waits(true, Some(9_999)), Some(9_999));
    }
}
