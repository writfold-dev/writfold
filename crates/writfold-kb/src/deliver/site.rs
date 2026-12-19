//! The harness's `deliver` site (#475): a delivery candidate is checked
//! over its exact bytes by the same evaluation `writfold kb deliver check`
//! runs (its prose rules, claims in text, citation checks, Vale and the
//! mode's script gates, receipts recorded as there), and it passes only
//! when `deliver status` derives it ready. Nothing is evaluated here: this
//! is the verb, asked in process, and its answer.
use crate::deliver::DeliverVerb;
use crate::{Request, Verb};
use std::path::Path;

/// What the check said.
pub struct Checked {
    /// Every check of the candidate's mode holds (the verb's exit 0).
    pub ready: bool,
    /// The verb's own text: each failure with its rule, line and fix.
    pub text: String,
}

/// Check candidate `id` of the current run (or of `run`) the way `kb
/// deliver check` does; `Err` says why the verb could not run.
pub fn check(
    kb: &Path,
    cwd: &Path,
    session: &str,
    (id, run): (&str, Option<&str>),
    now: Option<i64>,
) -> Result<Checked, String> {
    let request = Request {
        verb: Verb::Deliver(DeliverVerb::Check {
            candidate: Some(id.to_owned()),
            check: None,
            run: run.map(str::to_owned),
            mode: None,
        }),
        kb: Some(kb.to_path_buf()),
        cwd: cwd.to_path_buf(),
        budget: crate::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now,
        probe: crate::write::no_probe,
        contain: Default::default(),
    };
    let out = crate::run_as(&request, Some(session)).map_err(|e| e.to_string())?;
    Ok(Checked {
        ready: out.exit == 0,
        text: out.text,
    })
}
