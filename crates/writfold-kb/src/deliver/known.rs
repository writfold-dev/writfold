//! What judging a candidate reads of its run as a whole, read once per
//! call (#254): the run's candidates with which of them are withdrawn
//! (for `invocation.bound`'s second-report fact) and each profile's
//! closure now. A reader that judges many candidates in one call (a
//! checklist grounding one `delivery:` reference per unit) shares one
//! [`Known`], so the run is listed once, not once per candidate. A fresh
//! `Known` reads exactly what a single judgement read before, so answers
//! are unchanged; it is never kept across a write. Tested IO, no decision.
use super::candidate::{self, Candidate};
use super::withdraw;
use crate::index::query::Rec;
use crate::session::Session;
use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;

/// One run's candidates, oldest first, and the IDs of those withdrawn.
pub struct Listed {
    /// `(run_dir, run)` they were read for.
    key: (String, String),
    pub cands: Vec<Candidate>,
    pub withdrawn: Vec<String>,
}

impl Listed {
    fn read(root: &std::path::Path, run_dir: &str, run: &str) -> Self {
        let cands = candidate::list(root, run_dir, run);
        let withdrawn = withdraw::ids(root, &cands, run);
        Self {
            key: (run_dir.to_owned(), run.to_owned()),
            cands,
            withdrawn,
        }
    }
}

/// The run-wide reads of one call, made on first use.
#[derive(Default)]
pub struct Known {
    listed: OnceCell<Listed>,
    /// Closure digest now, by run and profile.
    closures: RefCell<BTreeMap<(String, String), Option<String>>>,
}

impl Known {
    /// `f` over the candidates of the run filed at `run_dir`: the first
    /// run asked for is read once and kept; any other is read afresh.
    pub fn with_run<R>(
        &self,
        root: &std::path::Path,
        (run_dir, run): (&str, &str),
        f: impl FnOnce(&Listed) -> R,
    ) -> R {
        let listed = self.listed.get_or_init(|| Listed::read(root, run_dir, run));
        if listed.key.0 == run_dir && listed.key.1 == run {
            f(listed)
        } else {
            f(&Listed::read(root, run_dir, run))
        }
    }

    /// The closure digest of profile `agent` now, for run `rec`, read once
    /// per run and profile.
    pub fn closure(&self, session: &Session<'_>, rec: &Rec, agent: &str) -> Option<String> {
        let key = (rec.id.clone(), agent.to_owned());
        if let Some(found) = self.closures.borrow().get(&key) {
            return found.clone();
        }
        let now = super::bound::closure_now(session, rec, agent);
        self.closures.borrow_mut().insert(key, now.clone());
        now
    }
}
