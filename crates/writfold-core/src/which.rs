//! Which KB a command, a hook or a session is about (#1694, #1676).
//!
//! Pure over the candidate list in order (`--kb`, `$WRITFOLD_KB`, project
//! `.writfold/kb.toml`, nearest KB above `cwd`, and `~/kb` when a person or
//! harness asks). Looking at directories and reading `.writfold/kb.toml` stay
//! in `writfold-index::workspace::which`.
//!
//! Laws (`proofs/Calculus/Which.lean`, linked by `which_choose_implements`):
//! 1. The first candidate that is a KB (before any refusal) is chosen.
//! 2. A named candidate that is not a KB refuses, never falling through.
//! 3. Only the last candidate may be created, only when `may_create` is true,
//!    only when it is not named and is absent (an existing non-KB last
//!    candidate refuses rather than being overwritten).
//! 4. An unreadable candidate always refuses, never falling through.

/// What a candidate in the order was found to be.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    /// Not present (omitted flag, unset variable, absent setting, or absent dir).
    Absent,
    /// A Writfold KB (`inventory/assets/` present).
    Kb,
    /// Present, or named by a flag/variable/setting, and not a Writfold KB.
    NotKb,
    /// Could not be read (e.g. an unreadable `.writfold/kb.toml`).
    Unreadable,
}

/// One candidate in the order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Candidate {
    /// True for `--kb`, `$WRITFOLD_KB` or `.writfold/kb.toml`; false for the
    /// nearest KB above `cwd` or `~/kb`.
    pub named: bool,
    pub state: State,
}

/// The decision over the ordered candidates.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Choice {
    /// Use candidate at this index.
    Use(usize),
    /// Refuse candidate at this index (named non-KB, unreadable, or an
    /// existing non-KB last candidate when `may_create` is true).
    Refuse(usize),
    /// Create the last candidate (only when `may_create`, unnamed and absent).
    Create(usize),
    /// No candidate is a KB and none may be created.
    None,
}

/// Choose the KB from the ordered candidates.
pub fn choose(candidates: &[Candidate], may_create: bool) -> Choice {
    let mut i = 0;
    while i < candidates.len() {
        let c = candidates[i];
        match c.state {
            State::Kb => return Choice::Use(i),
            State::Unreadable => return Choice::Refuse(i),
            State::NotKb => {
                if c.named {
                    return Choice::Refuse(i);
                }
            }
            State::Absent => {}
        }
        i += 1;
    }
    if may_create && !candidates.is_empty() {
        let last = candidates.len() - 1;
        let c = candidates[last];
        if !c.named {
            match c.state {
                State::Absent => return Choice::Create(last),
                State::NotKb => return Choice::Refuse(last),
                State::Kb | State::Unreadable => {}
            }
        }
    }
    Choice::None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_kb_before_any_refusal_wins() {
        let list = [
            Candidate {
                named: true,
                state: State::Absent,
            },
            Candidate {
                named: false,
                state: State::Kb,
            },
            Candidate {
                named: false,
                state: State::Kb,
            },
        ];
        assert_eq!(choose(&list, false), Choice::Use(1));
        assert_eq!(choose(&list, true), Choice::Use(1));
    }

    #[test]
    fn named_non_kb_or_unreadable_refuses_without_falling_through() {
        let named_bad = [
            Candidate {
                named: true,
                state: State::NotKb,
            },
            Candidate {
                named: false,
                state: State::Kb,
            },
        ];
        assert_eq!(choose(&named_bad, false), Choice::Refuse(0));
        assert_eq!(choose(&named_bad, true), Choice::Refuse(0));

        let unreadable = [
            Candidate {
                named: false,
                state: State::Unreadable,
            },
            Candidate {
                named: false,
                state: State::Kb,
            },
        ];
        assert_eq!(choose(&unreadable, false), Choice::Refuse(0));
        assert_eq!(choose(&unreadable, true), Choice::Refuse(0));
    }

    #[test]
    fn only_last_unnamed_absent_candidate_may_be_created() {
        let all_absent = [
            Candidate {
                named: true,
                state: State::Absent,
            },
            Candidate {
                named: false,
                state: State::Absent,
            },
        ];
        assert_eq!(choose(&all_absent, false), Choice::None);
        assert_eq!(choose(&all_absent, true), Choice::Create(1));

        let last_named = [Candidate {
            named: true,
            state: State::Absent,
        }];
        assert_eq!(choose(&last_named, true), Choice::None);

        let last_exists_non_kb = [
            Candidate {
                named: false,
                state: State::Absent,
            },
            Candidate {
                named: false,
                state: State::NotKb,
            },
        ];
        assert_eq!(choose(&last_exists_non_kb, false), Choice::None);
        assert_eq!(choose(&last_exists_non_kb, true), Choice::Refuse(1));
    }
}
