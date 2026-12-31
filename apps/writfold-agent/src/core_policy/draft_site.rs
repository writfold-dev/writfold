//! Checkpoint draft, pre-compact ledger cut, and session-end draft hooks for
//! [`CorePolicy`] (#467, #483).
use super::CorePolicy;
use super::stop_input::event_input;
use serde_json::{Map, Value};
use writfold_harness::site::Verdict;
use writfold_kb::guard::ledger;

impl CorePolicy {
    /// Core's checkpoint draft for `event`; a draft that cannot be written
    /// refuses. A draft is never a checkpoint: `kb checkpoint` decides.
    pub(super) fn draft(&self, event: &str, input: &Map<String, Value>) -> Result<(), Verdict> {
        writfold_kb::hook::draft(event, &self.ws, input, &self.cwd, self.now())
            .map(|_| ())
            .map_err(|why| {
                Verdict::deny(
                    &format!("the checkpoint draft was not written at {event}: {why}"),
                    "put the KB under Git (git init) and free its Git directory",
                )
            })
    }

    /// The context is about to be cut: the ledger's cut and the draft.
    pub(super) fn pre_compact(&mut self) -> Verdict {
        let input = event_input(
            "PreCompact",
            &self.session,
            &self.cwd,
            &[("trigger", "auto")],
        );
        if let Some(why) = ledger::cut_at_compact(&self.ws, &input, self.now()) {
            return Verdict::deny(
                &format!("the session ledger was not cut before the context cut: {why}"),
                "free the disk or fix the permissions of the KB's Git directory",
            );
        }
        match self.draft("pre-compact", &input) {
            Ok(()) => Verdict::pass(),
            Err(refused) => refused,
        }
    }

    /// The same, in the engine's own word for it.
    pub(super) fn end_as(&mut self, reason: &str) -> Verdict {
        let input = event_input(
            "SessionEnd",
            &self.session,
            &self.cwd,
            &[("reason", reason)],
        );
        match self.draft("session-end", &input) {
            Ok(()) => Verdict::pass(),
            Err(refused) => refused,
        }
    }
}
