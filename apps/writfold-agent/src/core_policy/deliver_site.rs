//! The `deliver` site's checks (#475): once the guard rules pass a delivery
//! call, its candidate (the call's subject) is checked over its exact
//! bytes by the evaluation `writfold kb deliver check` runs
//! ([`writfold_kb::deliver::site::check`]); the call passes only when the
//! candidate is ready. A candidate that is not ready is refused with the
//! verb's own report: each failure with its rule, its line and its fix.
use super::CorePolicy;
use writfold_harness::{site::Verdict, tool::Call};

/// The most of the report the refusal shows, in characters.
const SHOWN: usize = 4_000;

impl CorePolicy {
    pub(super) fn delivery_checked(&mut self, call: &Call) -> Verdict {
        let id = call.subject.trim();
        let checked = writfold_kb::deliver::site::check(
            &self.ws.root,
            &self.cwd,
            &self.session,
            (id, None),
            Some(self.now()),
        );
        match checked {
            Ok(done) if done.ready => Verdict::pass(),
            Ok(done) => {
                let report: String = done.text.trim_end().chars().take(SHOWN).collect();
                Verdict::deny(
                    &format!("delivery candidate {id} is not ready:\n{report}"),
                    &format!("repair the candidate, then writfold kb deliver check {id}"),
                )
            }
            Err(why) => Verdict::deny(
                &format!(
                    "delivery candidate {id} could not be checked: {why}; an undecided site never passes"
                ),
                "writfold kb deliver status",
            ),
        }
    }
}
