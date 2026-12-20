//! `run.closed-when-done` (#399, RFC 2026-12-20-closed-when-done): the
//! session's own run has finished its plan, a close would pass clean under
//! the run policy, and the run is still open. Reading the plan and the
//! policy and wording the refusal are here; the verdict is the proved
//! [`writfold_core::guard::require::closed_when_done`].
use super::{Facts, Owed, close};
use crate::plan::Loaded;
use crate::runs::policy;
use crate::session::Session;
use std::path::Path;
use writfold_core::guard::Fact;
use writfold_core::guard::require::closed_when_done;
use writfold_core::passage::{Passage, pass_named};

/// Whether a close of the run would pass clean under the run policy, as
/// `status --set closed` decides it: no policy asks nothing.
fn clean(
    session: &Session<'_>,
    rec: &crate::index::query::Rec,
    cwd: &Path,
) -> Result<bool, String> {
    let found = policy::read(&session.ws.root)?;
    let requires = match found {
        Some(p) => p.close_requires,
        None => return Ok(true),
    };
    let owed = close::for_run(session, rec, cwd, &requires);
    let facts: Vec<Fact> = owed.iter().map(|o| o.fact).collect();
    Ok(pass_named(requires.len(), &facts, false, false) == Passage::Clean)
}

pub(super) fn owed(session: &Session<'_>, facts: &Facts, cwd: &Path) -> Owed {
    // No run for this session: nothing to close.
    let Ok(rec) = &facts.run else {
        return Owed::of(Fact::Met, String::new());
    };
    let id = &rec.id;
    let unknown = |why: String| {
        Owed::of(
            Fact::Unknown,
            format!("cannot tell whether run {id} finished its plan ({why})"),
        )
    };
    let loaded = match Loaded::open(session, Some(id), None, cwd) {
        Ok(l) => l,
        Err(e) => return unknown(format!("the plan cannot be read: {e}")),
    };
    let policy = match policy::read(&session.ws.root) {
        Ok(p) => p,
        Err(why) => return unknown(why),
    };
    // A plan reads complete when every step is closed; without a plan
    // nothing says finished, except that with no run policy either every
    // close is clean and "finished" has no meaning: unknown.
    let done = match (loaded.graph.planned(), loaded.graph.current()) {
        (true, None) => Fact::Met,
        (true, Some(_)) => Fact::Unmet,
        (false, _) if policy.is_none() => {
            return unknown("the run has no plan and there is no run policy".into());
        }
        (false, _) => Fact::Unmet,
    };
    let clean = match clean(session, rec, cwd) {
        Ok(c) => c,
        Err(why) => return unknown(why),
    };
    let fact = closed_when_done(done, clean, facts.state == "open");
    Owed::of(
        fact,
        format!(
            "run {id} finished its plan and is still open; next: writfold kb status {id} --set closed"
        ),
    )
}
