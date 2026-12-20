//! Each requirement's fact, from what the caller found when it looked it
//! up: whether there was anything to look at, and whether it could be
//! read. A requirement that could not be judged is [`Fact::Unknown`],
//! which never passes ([`super::decide`]).
use super::Fact;

/// Whether the thing a requirement judges was looked at, and could be read.
pub enum Looked {
    /// There was nothing to look at (no current run).
    No,
    /// It could not be read or judged.
    Failed,
    Read,
}

/// `run.current`: met only for a current run that is open.
pub fn run_current(found: bool, open: bool) -> Fact {
    if found && open {
        Fact::Met
    } else {
        Fact::Unmet
    }
}

/// `step.met`: with no current run, unmet; when the plan or the step's
/// gates could not be read, unknown; otherwise met when the run has no
/// plan, the plan has no current step, or the current step owes nothing.
pub fn step_fact(read: Looked, planned: bool, has_current: bool, owed: usize) -> Fact {
    match read {
        Looked::No => Fact::Unmet,
        Looked::Failed => Fact::Unknown,
        Looked::Read => {
            if !planned || !has_current || owed == 0 {
                Fact::Met
            } else {
                Fact::Unmet
            }
        }
    }
}

/// `step.settled` (#79): [`step_fact`], except that a current loop step
/// whose rounds are all used without meeting its gates (spent) is also
/// settled: nothing is left for the session to do there but report. An
/// unread plan is never settled.
pub fn settled_fact(
    read: Looked,
    planned: bool,
    has_current: bool,
    owed: usize,
    spent: bool,
) -> Fact {
    match read {
        Looked::No => Fact::Unmet,
        Looked::Failed => Fact::Unknown,
        Looked::Read => {
            if spent {
                return Fact::Met;
            }
            step_fact(Looked::Read, planned, has_current, owed)
        }
    }
}

/// `gate:<id>`: unknown unless the gates were judged; then met only when
/// the gate is defined and met.
pub fn gate_fact(read: Looked, defined: bool, met: bool) -> Fact {
    match read {
        Looked::No | Looked::Failed => Fact::Unknown,
        Looked::Read => {
            if defined && met {
                Fact::Met
            } else {
                Fact::Unmet
            }
        }
    }
}

/// `gates.met`: unknown unless the gates were judged; then
/// [`super::gates_fact`] of the counts.
pub fn gates_read(read: Looked, owed: usize, unmet: usize, invalid: usize) -> Fact {
    match read {
        Looked::No | Looked::Failed => Fact::Unknown,
        Looked::Read => super::gates_fact(owed, unmet, invalid),
    }
}

/// How much of a session's ledger could be read for one kind of event
/// (#186, RFC 2026-11-27-session-ledger).
pub enum Ledger {
    /// Every line read.
    Whole,
    /// Some line did not parse, or the file passed its cap.
    Partial,
    /// The ledger could not be read.
    Unreadable,
    /// The binding does not report this kind of event.
    Unreported,
    /// No session is known.
    None,
}

/// `saw:<kind>:<pattern>`: `current` says a matching event is in the
/// ledger, since the last cut, by the judged actor, about the present
/// bytes. A match about other bytes (stale) is not current; the caller
/// names it in the refusal. Over a ledger that reads this is
/// [`crate::account::search`]; otherwise it is unknown.
pub fn saw_fact(ledger: Ledger, current: bool) -> Fact {
    match ledger {
        Ledger::Whole => crate::account::search(true, current),
        Ledger::Partial => crate::account::search(false, current),
        Ledger::Unreadable | Ledger::Unreported | Ledger::None => Fact::Unknown,
    }
}

/// `run.closed-when-done` (#399): a requirement on the session's own run.
/// `done` is the plan's summary (met: it reads complete; unknown: it could
/// not be read), `clean` whether a close would pass clean under the run's
/// policy (law L, `passage::pass`), `open` whether the run is open.
/// Unknown for an unread plan; met while work is owed (nothing to close
/// yet); for a finished plan unmet exactly when the run is open and a
/// close would be clean.
pub fn closed_when_done(done: Fact, clean: bool, open: bool) -> Fact {
    match done {
        Fact::Unknown => Fact::Unknown,
        Fact::Unmet => Fact::Met,
        Fact::Met => {
            if open && clean {
                Fact::Unmet
            } else {
                Fact::Met
            }
        }
    }
}

/// How a skill requirement's declaration stands (RFC 2026-12-19-skill-load-witness).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Declared {
    /// No file declares the skill: it is judged by name, as before.
    Undeclared,
    /// A file declares it and its bytes could not be read.
    Unreadable,
    /// A file declares it and its bytes are known.
    Declared,
}

/// A ledger line's digest, compared by the caller with the digest of the
/// declared bytes as they are now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Digest {
    /// The line carries none.
    Absent,
    /// It is the digest of the declared bytes now.
    Same,
    /// It is some other digest: the bytes have changed since.
    Differs,
}

/// One ledger line of the judged actor since the cut, as far as a skill
/// requirement is concerned.
#[derive(Clone, Copy)]
pub enum Entry {
    /// A skill load that names the skill.
    Load(Digest),
    /// A read of the skill's declared file; `whole` says the read was whole.
    Read(Digest, bool),
    /// Any other line.
    Elsewhere,
}

/// Whether one line witnesses the skill. A declared skill is witnessed only
/// by its current bytes: a load whose digest is the declared one, or a
/// whole read of the declared file at that digest. An undeclared skill is
/// witnessed by a load's name, as before.
pub fn load_counts(declared: Declared, line: Entry) -> bool {
    match declared {
        Declared::Undeclared => matches!(line, Entry::Load(_)),
        Declared::Unreadable => false,
        Declared::Declared => match line {
            Entry::Load(d) => matches!(d, Digest::Same),
            Entry::Read(d, whole) => whole && matches!(d, Digest::Same),
            Entry::Elsewhere => false,
        },
    }
}

/// `saw:skill:<id>`: [`saw_fact`] over the lines [`load_counts`] accepts
/// (`current`: some line does), except that a declaration whose bytes could
/// not be read is unknown, never a pass.
pub fn load_fact(declared: Declared, ledger: Ledger, current: bool) -> Fact {
    match declared {
        Declared::Unreadable => Fact::Unknown,
        Declared::Undeclared | Declared::Declared => saw_fact(ledger, current),
    }
}

/// What the KB clone's branch tracks (`kb.published`, #242).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Upstream {
    /// The branch tracks a remote-tracking ref that exists.
    Tracked,
    /// It tracks none, or the one it tracks is gone.
    Absent,
    /// `HEAD` is detached, the branch has no commit, or Git could not be read.
    Unreadable,
}

/// `kb.published`: every KB record of this clone is on the upstream its
/// branch tracks, as last fetched or pushed. An unpublished file or a
/// commit ahead is a witness; a branch that tracks nothing holds at least
/// its own tip; an upstream that cannot be read is unknown, never met.
pub fn published_fact(upstream: Upstream, ahead: u64, unpublished_files: u64) -> Fact {
    if unpublished_files > 0 {
        Fact::Unmet
    } else {
        match upstream {
            Upstream::Tracked => {
                if ahead > 0 {
                    Fact::Unmet
                } else {
                    Fact::Met
                }
            }
            Upstream::Absent => Fact::Unmet,
            Upstream::Unreadable => Fact::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Ledger, Looked, closed_when_done, gate_fact, gates_read, run_current, saw_fact, step_fact,
    };

    #[test]
    fn a_session_fact_needs_a_witness_and_a_whole_ledger_to_say_no() {
        for current in [false, true] {
            let read = if current { Fact::Met } else { Fact::Unmet };
            assert_eq!(saw_fact(Ledger::Whole, current), read);
            let partial = if current { Fact::Met } else { Fact::Unknown };
            assert_eq!(saw_fact(Ledger::Partial, current), partial);
            for l in [Ledger::Unreadable, Ledger::Unreported, Ledger::None] {
                assert_eq!(saw_fact(l, current), Fact::Unknown);
            }
        }
    }
    use crate::guard::Fact;

    fn looks() -> [Looked; 3] {
        [Looked::No, Looked::Failed, Looked::Read]
    }

    #[test]
    fn facts_are_met_only_when_read_and_holding() {
        for found in [false, true] {
            for open in [false, true] {
                assert_eq!(run_current(found, open) == Fact::Met, found && open);
            }
        }
        for read in looks() {
            let was_read = matches!(read, Looked::Read);
            for planned in [false, true] {
                for current in [false, true] {
                    for owed in 0..3 {
                        let got = step_fact(Looked::Read, planned, current, owed);
                        let want = !planned || !current || owed == 0;
                        assert_eq!(got == Fact::Met, want);
                    }
                }
            }
            for defined in [false, true] {
                for met in [false, true] {
                    let got = gate_fact(clone(&read), defined, met);
                    assert_eq!(got == Fact::Met, was_read && defined && met);
                    assert_eq!(got == Fact::Unknown, !was_read);
                }
            }
            let got = gates_read(clone(&read), 1, 0, 0);
            assert_eq!(got == Fact::Met, was_read);
        }
        assert_eq!(step_fact(Looked::No, true, true, 0), Fact::Unmet);
        assert_eq!(step_fact(Looked::Failed, false, false, 0), Fact::Unknown);
    }

    fn clone(read: &Looked) -> Looked {
        match read {
            Looked::No => Looked::No,
            Looked::Failed => Looked::Failed,
            Looked::Read => Looked::Read,
        }
    }

    #[test]
    fn published_is_met_only_when_tracked_and_nothing_is_ahead() {
        use super::{Upstream, published_fact};
        assert_eq!(published_fact(Upstream::Tracked, 0, 0), Fact::Met);
        assert_eq!(published_fact(Upstream::Tracked, 1, 0), Fact::Unmet);
        assert_eq!(published_fact(Upstream::Unreadable, 0, 1), Fact::Unmet);
        assert_eq!(published_fact(Upstream::Absent, 0, 0), Fact::Unmet);
        assert_eq!(published_fact(Upstream::Unreadable, 0, 0), Fact::Unknown);
    }

    #[test]
    fn a_declared_skill_is_witnessed_by_its_current_bytes_only() {
        use super::{Declared, Digest, Entry, load_counts, load_fact};
        let digests = [Digest::Absent, Digest::Same, Digest::Differs];
        for d in digests {
            let same = matches!(d, Digest::Same);
            assert_eq!(load_counts(Declared::Declared, Entry::Load(d)), same);
            assert!(load_counts(Declared::Undeclared, Entry::Load(d)));
            for whole in [false, true] {
                assert_eq!(
                    load_counts(Declared::Declared, Entry::Read(d, whole)),
                    same && whole
                );
                assert!(!load_counts(Declared::Undeclared, Entry::Read(d, whole)));
            }
        }
        assert!(!load_counts(Declared::Declared, Entry::Elsewhere));
        for current in [false, true] {
            for l in [
                Ledger::Whole,
                Ledger::Partial,
                Ledger::Unreadable,
                Ledger::None,
            ] {
                assert_eq!(
                    load_fact(Declared::Unreadable, clone_ledger(&l), current),
                    Fact::Unknown
                );
                let want = saw_fact(clone_ledger(&l), current);
                assert_eq!(
                    load_fact(Declared::Declared, clone_ledger(&l), current),
                    want
                );
                assert_eq!(load_fact(Declared::Undeclared, l, current), want);
            }
        }
    }

    fn clone_ledger(l: &Ledger) -> Ledger {
        match l {
            Ledger::Whole => Ledger::Whole,
            Ledger::Partial => Ledger::Partial,
            Ledger::Unreadable => Ledger::Unreadable,
            Ledger::Unreported => Ledger::Unreported,
            Ledger::None => Ledger::None,
        }
    }

    #[test]
    fn a_finished_open_run_with_a_clean_close_is_unmet_and_nothing_else_is() {
        for done in [Fact::Met, Fact::Unmet, Fact::Unknown] {
            for clean in [true, false] {
                for open in [true, false] {
                    let want = match done {
                        Fact::Unknown => Fact::Unknown,
                        Fact::Unmet => Fact::Met,
                        Fact::Met if open && clean => Fact::Unmet,
                        Fact::Met => Fact::Met,
                    };
                    assert_eq!(closed_when_done(done, clean, open), want);
                }
            }
        }
    }
}
