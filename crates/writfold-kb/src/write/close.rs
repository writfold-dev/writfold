//! Closing a run under a run policy (#245, RFC 2026-11-29-run-records):
//! closed cleanly, closed on the record as unfinished, or refused, as the
//! proved [`writfold_core::passage::pass`] answers (law L). Without
//! `.writfold/runs.toml` a close is clean, as before (`no_policy_is_declared`).
//! Gathering the facts is the guard's own code; this module is tested.
use crate::error::{KbError, Result};
use crate::guard::require::close::for_run;
use crate::index::query::Rec;
use crate::runs::policy::{self, FILE};
use crate::session::Session;
use std::path::Path;
use writfold_core::guard::Fact;
use writfold_core::passage::{Passage, pass};

/// Decide a close of `rec`. `Ok(None)`: clean. `Ok(Some(over))`: on the
/// record with what was owed (possibly nothing, when no policy asks).
/// `Err`: refused, with each unmet requirement and the incomplete form.
pub fn decide(
    session: &Session<'_>,
    rec: &Rec,
    (incomplete, note): (bool, Option<&str>),
    cwd: &Path,
) -> Result<Option<Vec<String>>> {
    let found = policy::read(&session.ws.root).map_err(KbError::Refused)?;
    let (asked, line, requires) = match &found {
        Some(p) if !p.close_requires.is_empty() => (true, p.line, p.close_requires.clone()),
        _ => (false, 0, Vec::new()),
    };
    let owed = if asked {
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
    match pass(asked, &facts, incomplete, note.is_some()) {
        Passage::Clean => Ok(None),
        Passage::OnRecord => Ok(Some(unmet)),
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
