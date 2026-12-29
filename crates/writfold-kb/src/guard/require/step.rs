//! The plan's current step as two requirements (`step.met` and
//! `step.settled`), read through [`crate::runs::facts::read_step`] (#1394).
use super::{Facts, Owed};
use crate::runs::facts;
use crate::session::Session;
use std::path::Path;
use writfold_core::guard::require::{Looked, settled_fact, step_fact};

/// A second `Looked` (kernel types carry no derives).
fn again(read: &Looked) -> Looked {
    match read {
        Looked::No => Looked::No,
        Looked::Failed => Looked::Failed,
        Looked::Read => Looked::Read,
    }
}

/// The same fact as `step.met` and `step.settled` would read it.
fn both(
    read: Looked,
    (planned, current, owed): (bool, bool, usize),
    spent: bool,
    text: String,
) -> (Owed, Owed) {
    let settled_text = match spent {
        true => "the current step is a spent loop: stop and report".to_owned(),
        false => text.clone(),
    };
    (
        Owed::of(step_fact(again(&read), planned, current, owed), text),
        Owed::of(
            settled_fact(read, planned, current, owed, spent),
            settled_text,
        ),
    )
}

pub(super) fn step(session: &Session<'_>, facts: &Facts, cwd: &Path) -> (Owed, Owed) {
    let rec = match &facts.run {
        Ok(rec) => rec,
        Err(why) => return both(Looked::No, (false, false, 0), false, why.clone()),
    };
    let status = facts::read_step(session, rec, cwd);
    both(
        status.read,
        (status.planned, status.current, status.owed),
        status.spent,
        status.text,
    )
}
