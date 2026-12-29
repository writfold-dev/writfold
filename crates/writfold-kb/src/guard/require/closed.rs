//! `run.closed-when-done` (#399, RFC 2026-12-20-closed-when-done): read
//! through [`crate::runs::facts::read_closed`] (#1394).
use super::{Facts, Owed, close};
use crate::runs::facts;
use crate::session::Session;
use std::path::Path;
use writfold_core::guard::Fact;
use writfold_core::guard::require::closed_when_done;
use writfold_core::passage::{Passage, pass_named};

pub(super) fn owed(session: &Session<'_>, facts: &Facts, cwd: &Path) -> Owed {
    // No run for this session: nothing to close.
    let Ok(rec) = &facts.run else {
        return Owed::of(Fact::Met, String::new());
    };
    let id = &rec.id;
    let status = match facts::read_closed(session, rec, cwd) {
        Ok(s) => s,
        Err(why) => {
            return Owed::of(
                Fact::Unknown,
                format!("cannot tell whether run {id} finished its plan ({why})"),
            );
        }
    };
    let clean = match status.policy {
        None => true,
        Some(policy) => {
            let owed = close::for_run(session, rec, cwd, &policy.close_requires);
            let items: Vec<Fact> = owed.iter().map(|o| o.fact).collect();
            pass_named(policy.close_requires.len(), &items, false, false) == Passage::Clean
        }
    };
    let fact = closed_when_done(status.done, clean, facts.state == "open");
    Owed::of(
        fact,
        format!(
            "run {id} finished its plan and is still open; next: writfold kb status {id} --set closed"
        ),
    )
}
