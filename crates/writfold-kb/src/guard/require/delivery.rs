//! `delivery.ready[:<mode>]` (#475): every live delivery candidate of the
//! current run (of that mode, when one is named) is ready, as `deliver
//! status` derives it: every check of its mode holds over its current
//! bytes ([`crate::deliver::status::ready`]), nothing re-judged here. A
//! withdrawn candidate is not live. The word is the universal
//! [`writfold_core::account::every`]: unmet by one candidate that is not
//! ready, met only when every candidate was read, otherwise unknown. A
//! run with no candidate of the mode holds it vacuously.
use super::Owed;
use crate::deliver::{candidate, recheck, status, withdraw};
use crate::index::query::Rec;
use crate::runs;
use crate::session::Session;
use writfold_core::account::every;
use writfold_core::guard::Fact;

/// The run's live candidates, read once for any mode asked.
pub struct Found {
    live: Vec<Live>,
    /// The candidate directory could not be listed.
    listed: bool,
}

/// One live candidate: its mode (`None` when its manifest could not be
/// read), and whether it is ready (`None` when it could not be judged).
struct Live {
    id: String,
    mode: Option<String>,
    ready: Option<bool>,
}

/// The run's live candidates and their readiness.
pub(super) fn gather(session: &Session<'_>, rec: &Rec) -> Found {
    let root = &session.ws.root;
    let run_dir = runs::dir(rec);
    let listed = match std::fs::read_dir(root.join(&run_dir)) {
        Ok(_) => true,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    };
    let cands = candidate::list(root, &run_dir, &rec.id);
    let live = cands
        .iter()
        .filter(|c| withdraw::of(root, c, &rec.id).is_none())
        .map(|c| {
            let mode = c.manifest.as_ref().ok().map(|m| m.mode.clone());
            let ready = mode.as_ref().and_then(|_| {
                let filings = status::Filings::read(root, c, &rec.id);
                let judged = recheck::judged(session, c, &filings).ok()?;
                Some(status::ready(&judged))
            });
            Live {
                id: c.id.clone(),
                mode,
                ready,
            }
        })
        .collect();
    Found { live, listed }
}

/// The requirement's fact for `mode` (every mode when `None`), with the
/// way to meet it.
pub(super) fn owed(found: Option<&Found>, mode: Option<&str>) -> Owed {
    let Some(found) = found else {
        return Owed::of(Fact::Unmet, "no current KB run to hold a delivery".into());
    };
    // A candidate whose mode cannot be read might be of this one.
    let asked = |l: &&Live| match (&l.mode, mode) {
        (_, None) => true,
        (Some(m), Some(want)) => m == want,
        (None, Some(_)) => true,
    };
    let counter = found
        .live
        .iter()
        .filter(asked)
        .find(|l| l.ready == Some(false));
    let unread = found.live.iter().filter(asked).any(|l| l.ready.is_none());
    let fact = every(found.listed && !unread, counter.is_some());
    let of = mode.map_or_else(String::new, |m| format!(" of mode {m}"));
    let text = match (fact, counter) {
        (Fact::Unknown, _) => format!(
            "cannot tell whether every delivery candidate{of} is ready: one could not be read or judged; next: writfold kb deliver status"
        ),
        (_, Some(c)) => format!(
            "delivery candidate {}{of} is not ready; next: writfold kb deliver check {}",
            c.id, c.id
        ),
        _ => String::new(),
    };
    Owed::of(fact, text)
}
