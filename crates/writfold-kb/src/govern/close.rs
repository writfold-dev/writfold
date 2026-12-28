//! Closing a run under a run policy (#245, RFC 2026-11-29-run-records):
//! closed cleanly, closed on the record as unfinished, or refused, as the
//! proved [`writfold_core::passage::pass`] answers (law L), and as law T's
//! edge makes of that answer ([`writfold_core::life::change`], #270):
//! closing a run that is closed is no change. Without
//! `.writfold/runs.toml` a close is clean, as before (`no_policy_is_declared`).
//! Gathering the facts is the guard's own code; this module is tested.
use crate::error::{KbError, Result};
use crate::guard::require::close::for_run;
use crate::index::query::Rec;
use crate::runs::policy::{self, FILE};
use crate::session::Session;
use crate::write::Op;
use crate::{plan, runs};
use std::path::Path;
use writfold_core::guard::Fact;
use writfold_core::life::{Way, change};
use writfold_core::passage::{Passage, pass_named};

/// What a change of a run's state comes to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Verdict {
    /// The run is in that state: nothing is written.
    Already,
    /// Written cleanly.
    Clean,
    /// Written on the record, with what was owed (possibly nothing).
    OnRecord(Vec<String>),
}

/// Decide a close of `rec` along `way` (law T's edge into `closed`).
/// `Err`: refused, with each unmet requirement and the incomplete form.
pub fn decide(
    session: &Session<'_>,
    rec: &Rec,
    way: Way,
    request: (bool, Option<&str>),
    cwd: &Path,
) -> Result<Verdict> {
    guarded(session, rec, way, request, cwd).map(|(verdict, _)| verdict)
}

/// Capture the epoch before any policy fact is looked up. Only a clean
/// passage through a policy depends on the route; an unfinished close is
/// still available when the requirements are unknown.
pub(super) fn guarded(
    session: &Session<'_>,
    rec: &Rec,
    way: Way,
    (incomplete, note): (bool, Option<&str>),
    cwd: &Path,
) -> Result<(Verdict, Option<Op>)> {
    let found = policy::read(&session.ws.root).map_err(KbError::Refused)?;
    let (asked, line, requires) = match &found {
        Some(p) if !p.close_requires.is_empty() => (true, p.line, p.close_requires.clone()),
        _ => (false, 0, Vec::new()),
    };
    let guard = (asked && way != Way::None && !incomplete).then(|| {
        let dir = runs::dir(rec);
        let graph = plan::fold::read(&session.ws.root, &dir, &rec.id);
        graph
            .resolved()
            .map(|()| plan::recheck::epoch_guard(&dir, &rec.id, graph.tip.as_deref()))
    });
    // Off the table nothing is asked of the policy.
    let owed = if asked && way != Way::None {
        for_run(session, rec, cwd, &requires)
    } else {
        Vec::new()
    };
    let facts: Vec<Fact> = owed.iter().map(|o| o.fact).collect();
    let unmet: Vec<String> = requires
        .iter()
        .zip(&owed)
        .filter(|(_, o)| o.fact != Fact::Met)
        .map(|(r, o)| {
            let word = if o.fact == Fact::Unknown {
                "unknown"
            } else {
                "unmet"
            };
            format!("{} [{word}] {}", r.name(), o.text)
        })
        .collect();
    let answer = if way == Way::None {
        Passage::Clean
    } else {
        // The count is what the policy names: a list that lost facts is
        // never clean (#294).
        let names = if asked { requires.len() } else { 0 };
        pass_named(names, &facts, incomplete, note.is_some())
    };
    match change(way, answer) {
        // Keep the guard's named refusal below if the route was unreadable.
        Passage::Clean => Ok((Verdict::Clean, guard.transpose()?)),
        Passage::OnRecord => Ok((Verdict::OnRecord(unmet), None)),
        Passage::Refused if way == Way::None => Ok((Verdict::Already, None)),
        Passage::Refused if incomplete => Err(KbError::Refused(format!(
            "run {} is not closed: --incomplete needs --note TEXT saying why it is closed unfinished",
            rec.id
        ))),
        Passage::Refused => Err(KbError::Refused(format!(
            "run {} is not closed: close_requires (@{FILE}:{line}) owes: {}; or close it as unfinished: writfold kb status {} --set closed --incomplete --note TEXT",
            rec.id,
            unmet.join("; "),
            rec.id
        ))),
    }
}
