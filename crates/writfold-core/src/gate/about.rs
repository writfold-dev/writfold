//! What a gate run is about (#1214,
//! `docs/rfcs/2026-12-24-gate-about.md`): a command gate may declare
//! names the caller gives a value for at each run (`about`, one line of
//! text; `about_files`, a file). The text values of a receipt are its
//! subject, the thing that was judged; the files are the state it was
//! judged in.
//!
//! The caller reads the values, digests them and groups a gate's receipts
//! by subject; the decisions are here:
//!
//! - [`same`] and [`bound`]: a receipt or a waiver is bound to the subject
//!   it recorded and to no other. File digests take no part.
//! - [`fresh`]: every file a reader gave is the one the receipt recorded.
//! - [`withdrawn`]: whether a withdrawal still covers its subject.
//! - [`answer`]: what a gate answers over its subjects, to a reader that
//!   names one and to a reader that names none.
//!
//! Nothing calls this module yet (#1215 does). In the Charon `start_from`
//! list with [`super::about`]; `proofs/Writfold/GateAbout.lean` states the
//! laws.

use alloc::vec::Vec;

/// One file given for a declared name, with the digest of its bytes (empty
/// when they could not be read).
pub struct File {
    pub name: Vec<u8>,
    pub digest: Vec<u8>,
}

/// One subject of a gate as it stands.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Subject {
    /// Met under the gate's `accept` ([`crate::policy::met`] of its
    /// standing).
    pub met: bool,
    /// A withdrawal covers it ([`withdrawn`]).
    pub withdrawn: bool,
}

/// What a gate answers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Answer {
    Met,
    /// Owed, by the subject at this place in the list.
    Unmet(usize),
    /// There is no subject to ask about: none yet, the named one is not
    /// there, or every one is withdrawn. Owed.
    NoSubject,
}

/// Whether two subjects are one: both read, and the same bytes (the digest
/// of the declared names and their text values, in canonical form).
pub fn same(recorded: &[u8], wanted: &[u8]) -> bool {
    !recorded.is_empty() && !wanted.is_empty() && crate::bytes::same(recorded, wanted)
}

/// [`super::bound`] under what the definition declares. One that declares
/// `about` binds a receipt or a waiver only to the subject it recorded
/// ([`same`]); one that declares none binds only what recorded none.
pub fn bound(
    same_run: bool,
    same_subject: bool,
    declared: bool,
    recorded: &[u8],
    wanted: &[u8],
    intact: bool,
) -> bool {
    let about = if declared {
        same(recorded, wanted)
    } else {
        recorded.is_empty()
    };
    super::bound(same_run, same_subject && about, intact)
}

/// Whether `recorded` names `given`, and holds its digest every time it
/// does.
fn file_holds(recorded: &[File], given: &File) -> bool {
    let mut named = false;
    let mut other = false;
    let mut index = 0;
    while index < recorded.len() {
        if crate::bytes::same(&recorded[index].name, &given.name) {
            named = true;
            if !crate::bytes::same(&recorded[index].digest, &given.digest) {
                other = true;
            }
        }
        index += 1;
    }
    named && !other && !given.digest.is_empty()
}

/// Whether every file a reader gave has the digest the receipt recorded for
/// that name. A reader that gives no file takes the recorded state.
pub fn fresh(recorded: &[File], given: &[File]) -> bool {
    let mut index = 0;
    while index < given.len() && file_holds(recorded, &given[index]) {
        index += 1;
    }
    index >= given.len()
}

/// Whether a withdrawal that saw receipts up to `upto` still covers its
/// subject, whose newest receipt is `newest` (0: none).
pub fn withdrawn(upto: u64, newest: u64) -> bool {
    newest <= upto
}

/// Whether a subject is asked about and not met.
fn asked_unmet(subject: Subject) -> bool {
    !subject.withdrawn && !subject.met
}

/// Whether some subject is not withdrawn.
fn some_asked(subjects: &[Subject]) -> bool {
    let mut index = 0;
    while index < subjects.len() && subjects[index].withdrawn {
        index += 1;
    }
    index < subjects.len()
}

/// The answer to a reader that names a subject: that subject's own
/// standing, withdrawn or not.
fn named_one(index: usize, subjects: &[Subject]) -> Answer {
    if index >= subjects.len() {
        Answer::NoSubject
    } else if subjects[index].met {
        Answer::Met
    } else {
        Answer::Unmet(index)
    }
}

/// The answer to a reader that names none: owed by the newest subject that
/// is asked about and not met; else met, when one is asked about.
fn all_subjects(subjects: &[Subject]) -> Answer {
    let mut index = subjects.len();
    while index > 0 && !asked_unmet(subjects[index - 1]) {
        index -= 1;
    }
    if index > 0 {
        Answer::Unmet(index - 1)
    } else if some_asked(subjects) {
        Answer::Met
    } else {
        Answer::NoSubject
    }
}

/// What a gate answers over `subjects`, oldest first, to a reader that
/// names the subject at `named`, or none.
pub fn answer(named: Option<usize>, subjects: &[Subject]) -> Answer {
    match named {
        Some(index) => named_one(index, subjects),
        None => all_subjects(subjects),
    }
}

#[cfg(test)]
mod tests;
