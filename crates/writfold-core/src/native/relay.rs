//! What an approval answer from outside a session's own terminal may pass (#1084,
//! `docs/rfcs/2026-12-23-sitting-mail.md`, `proofs/Calculus/Relay.lean`).
//! Nothing here is wired yet (#1085).
//!
//! `Through::Program` ("through the calling program") and `Through::Approvals`
//! ("in a terminal (approvals)") record the path that appended the answer, not
//! a person. Writfold cannot tell an answer the operator gave from one a
//! program running as the operator made up.
//!
//! Laws (each a theorem in `Calculus.Relay`, linked by `relay_passes_implements`):
//! - `no_always_taken`: a refusal is taken, for every kind and path.
//! - `program_yes_needs_listed`: a yes through `Program` is taken only if `listed`.
//! - `program_yes_closed`: a yes through `Program` is taken only for `Change`,
//!   `Network` or `Web`.
//! - `never_passed_on`: for each of `Folder`, `SignIn`, `Deliver`, `Publish`,
//!   `Commit`, `Outside`, `Owed`, `Grant` and `WayOut`, a yes through `Program`
//!   is refused even with `listed` true.
//! - `absent_never_session`: with no operator, `Session` is refused on every path.
//! - `terminal_unchanged`: through `Terminal` with an operator, `Take` for every verdict.
//! - `approvals_once`: through `Approvals`, `Once` and `Refuse` are taken for
//!   every kind, and `Session` is refused.

use super::approval::Answer;

/// The kind of approval request being answered (#1084).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Change,
    Network,
    Web,
    Folder,
    SignIn,
    Deliver,
    Publish,
    Commit,
    Outside,
    Owed,
    Grant,
    WayOut,
}

/// The path by which an answer arrived (#1084). Records a path, not a person.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Through {
    Terminal,
    Approvals,
    Program,
}

/// Why an answer is refused by the relay gate (#1084).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Why {
    NotListed,
    NeverPassedOn,
    NoSessionForm,
}

/// Whether an answer is taken or refused (#1084).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Passed {
    Take,
    Refuse(Why),
}

/// Whether an answer arriving via `through` is taken for a request of `kind` (#1084).
pub fn passes(
    kind: Kind,
    verdict: Answer,
    through: Through,
    listed: bool,
    present: bool,
) -> Passed {
    match verdict {
        Answer::Refuse => Passed::Take,
        Answer::Session => match through {
            Through::Terminal => {
                if present {
                    Passed::Take
                } else {
                    Passed::Refuse(Why::NoSessionForm)
                }
            }
            Through::Approvals | Through::Program => Passed::Refuse(Why::NoSessionForm),
        },
        Answer::Once => match through {
            Through::Terminal | Through::Approvals => Passed::Take,
            Through::Program => match kind {
                Kind::Change | Kind::Network | Kind::Web => {
                    if listed {
                        Passed::Take
                    } else {
                        Passed::Refuse(Why::NotListed)
                    }
                }
                Kind::Folder
                | Kind::SignIn
                | Kind::Deliver
                | Kind::Publish
                | Kind::Commit
                | Kind::Outside
                | Kind::Owed
                | Kind::Grant
                | Kind::WayOut => Passed::Refuse(Why::NeverPassedOn),
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_KINDS: [Kind; 12] = [
        Kind::Change,
        Kind::Network,
        Kind::Web,
        Kind::Folder,
        Kind::SignIn,
        Kind::Deliver,
        Kind::Publish,
        Kind::Commit,
        Kind::Outside,
        Kind::Owed,
        Kind::Grant,
        Kind::WayOut,
    ];

    const NEVER_PASSED: [Kind; 9] = [
        Kind::Folder,
        Kind::SignIn,
        Kind::Deliver,
        Kind::Publish,
        Kind::Commit,
        Kind::Outside,
        Kind::Owed,
        Kind::Grant,
        Kind::WayOut,
    ];

    #[test]
    fn refusal_is_always_taken_and_absent_never_takes_session() {
        for kind in ALL_KINDS {
            for through in [Through::Terminal, Through::Approvals, Through::Program] {
                for listed in [false, true] {
                    for present in [false, true] {
                        assert_eq!(
                            passes(kind, Answer::Refuse, through, listed, present),
                            Passed::Take
                        );
                    }
                    assert_eq!(
                        passes(kind, Answer::Session, through, listed, false),
                        Passed::Refuse(Why::NoSessionForm)
                    );
                }
            }
        }
    }

    #[test]
    fn program_yes_is_closed_and_requires_listed() {
        for kind in [Kind::Change, Kind::Network, Kind::Web] {
            assert_eq!(
                passes(kind, Answer::Once, Through::Program, true, false),
                Passed::Take
            );
            assert_eq!(
                passes(kind, Answer::Once, Through::Program, false, false),
                Passed::Refuse(Why::NotListed)
            );
        }
        for kind in NEVER_PASSED {
            assert_eq!(
                passes(kind, Answer::Once, Through::Program, true, false),
                Passed::Refuse(Why::NeverPassedOn)
            );
        }
    }

    #[test]
    fn approvals_takes_once_and_refuse_never_session() {
        for kind in ALL_KINDS {
            for present in [false, true] {
                assert_eq!(
                    passes(kind, Answer::Once, Through::Approvals, false, present),
                    Passed::Take
                );
                assert_eq!(
                    passes(kind, Answer::Refuse, Through::Approvals, false, present),
                    Passed::Take
                );
                assert_eq!(
                    passes(kind, Answer::Session, Through::Approvals, true, present),
                    Passed::Refuse(Why::NoSessionForm)
                );
            }
        }
    }
}
