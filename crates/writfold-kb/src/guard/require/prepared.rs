//! `invocation.prepared:<profile>` (#250): the current run holds an
//! invocation of that profile with no report yet, the state `resume`
//! derives as `prepared`. A witness is enough; a run whose invocation
//! records could not all be read never says "none" (`account::search`,
//! `absence_needs_whole`). Judged from tracked text only.
use super::Owed;
use crate::agents::invocation;
use crate::deliver::{candidate, withdraw};
use crate::index::query::Rec;
use crate::runs;
use std::path::Path;
use writfold_core::account::search;
use writfold_core::guard::Fact;

/// Whether every record read, and each invocation's profile and state.
pub type Found = (bool, Vec<(String, &'static str)>);

/// The run's invocations, as `resume` derives them.
pub(super) fn gather(root: &Path, rec: &Rec) -> Found {
    let run_dir = runs::dir(rec);
    let listed = match std::fs::read_dir(root.join(&run_dir).join(invocation::DIR)) {
        Ok(_) => true,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    };
    let found = invocation::list(root, &run_dir, &rec.id);
    let cands = candidate::list(root, &run_dir, &rec.id);
    let withdrawn = withdraw::ids(root, &cands, &rec.id);
    let whole = listed && found.iter().all(|f| f.record.is_ok());
    let states = (found.iter())
        .filter_map(|f| {
            let r = f.record.as_ref().ok()?;
            Some((
                r.agent.clone(),
                invocation::state(&found, &cands, &withdrawn, &f.id),
            ))
        })
        .collect();
    (whole, states)
}

/// The requirement's fact for `profile`, with the way to meet it.
pub(super) fn owed(found: Option<&Found>, profile: &str) -> Owed {
    let Some((whole, states)) = found else {
        return Owed::of(
            Fact::Unmet,
            "no current KB run to hold an invocation".into(),
        );
    };
    let witness = states.iter().any(|(a, s)| a == profile && *s == "prepared");
    let fact = search(*whole, witness);
    let text = match fact {
        Fact::Unknown => format!(
            "cannot tell whether an invocation of {profile} is prepared: the run's invocation records could not all be read"
        ),
        _ => format!(
            "no prepared invocation of {profile} in the current run; next: writfold kb agent prepare {profile} --input FILE --out DIR --for <gate>.<item>"
        ),
    };
    Owed::of(fact, text)
}
