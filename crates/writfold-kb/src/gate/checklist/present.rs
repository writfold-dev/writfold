//! The present standing of each cited reference, read once per reference
//! while a checklist is judged ([`super::judge`]): whether it moved since
//! its row recorded it, or names a file that is not here (#239), decided
//! by the proved `ground::cited`.
use super::cover::Cover;
use crate::error::Result;
use crate::gate::ground::{self, Context};
use std::collections::BTreeMap;
use writfold_core::grounding::Grounding;

/// The standing word of a reference whose recorded file is not here.
pub(super) const NOT_HERE: &str = "not-here";

/// The present standing of each reference, read once per reference.
pub(super) struct Present<'c, 's, 'r> {
    pub(super) cx: &'c Context<'s, 'r>,
    /// The run's observations, for what a look was recorded for.
    pub(super) observed: Vec<crate::observe::Filed>,
    pub(super) seen: BTreeMap<String, (Grounding, String)>,
    /// References grounded by a verdict read from a check receipt.
    pub(super) recorded: std::collections::BTreeSet<String>,
}

impl Present<'_, '_, '_> {
    pub(super) fn looks(&self) -> super::bound::Looks<'_> {
        super::bound::Looks {
            observed: &self.observed,
            root: &self.cx.session.ws.root,
        }
    }

    /// The `looked:` line for `gate`.`item`; when the newest look kept a
    /// snapshot, JSON also carries what that snapshot reads now.
    pub(super) fn looked(&self, gate: &str, item: &str) -> Result<Option<crate::emit::More>> {
        let Some(mut more) = crate::observe::looked(&self.observed, gate, item) else {
            return Ok(None);
        };
        let newest = more.path.clone().unwrap_or_default();
        let token = (self.observed.iter())
            .find(|f| f.path == newest)
            .and_then(|f| f.parsed.as_ref().ok()?.snapshot.clone());
        if let Some(token) = token {
            let found = crate::parse::cite::tokens(&token);
            let (repo, rev, path) = match found.first() {
                Some(c) => (c.repo.clone(), c.rev.clone(), c.path.clone()),
                None => (None, None, None),
            };
            let checked = ground::verdicts(self.cx, found, &newest)?;
            let verdict = checked.first().map(|c| c.verdict.name());
            let value = serde_json::json!({
                "store": repo, "rev": rev, "path": path,
                "verdict": verdict, "basis": "pin",
            });
            more.extra.push(("snapshot", value));
        }
        Ok(Some(more))
    }

    /// The first cited reference that is not grounded as recorded:
    /// `(reference, then, now)`.
    pub(super) fn moved(&mut self, c: &Cover) -> Result<Option<(String, String, String)>> {
        for e in &c.evidence {
            let now = match self.seen.get(&e.reference) {
                Some(now) => now.clone(),
                None => {
                    let r = ground::resolve(self.cx, &e.reference)?;
                    if r.recorded {
                        self.recorded.insert(e.reference.clone());
                    }
                    let now = (r.grounding, r.standing);
                    self.seen.insert(e.reference.clone(), now.clone());
                    now
                }
            };
            // A file of the run the row recorded that is not in this clone
            // is not here: nothing to compare, never `moved` (#239).
            let here = (e.path.as_deref()).is_none_or(|p| {
                !p.starts_with("runs/") || self.cx.session.ws.root.join(p).exists()
            });
            match writfold_core::ground::cited(here, now.0, now.1 == e.standing) {
                writfold_core::ground::Cited::Stands => {}
                writfold_core::ground::Cited::Moved => {
                    return Ok(Some((e.reference.clone(), e.standing.clone(), now.1)));
                }
                writfold_core::ground::Cited::NotHere => {
                    let path = e.path.clone().unwrap_or_else(|| e.reference.clone());
                    return Ok(Some((path, e.standing.clone(), NOT_HERE.into())));
                }
            }
        }
        Ok(None)
    }

    /// How many of the row's references were grounded by a receipt.
    /// Whether the row cites a look of this run that kept a snapshot (its
    /// grounding already requires the snapshot to read fresh).
    pub(super) fn snapshotted(&self, c: &Cover) -> bool {
        (c.evidence.iter())
            .filter_map(|e| e.path.as_deref())
            .filter_map(|p| self.observed.iter().find(|f| f.path == p))
            .any(|f| f.parsed.as_ref().is_ok_and(|o| o.snapshot.is_some()))
    }

    pub(super) fn recorded(&self, c: &Cover) -> usize {
        let cited = c.evidence.iter();
        cited
            .filter(|e| self.recorded.contains(&e.reference))
            .count()
    }
}
