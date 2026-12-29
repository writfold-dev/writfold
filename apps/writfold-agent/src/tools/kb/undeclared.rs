//! A gate with no declared `outputs`, under the free run (#1350).
use super::{Kb, Request};
use std::sync::atomic::Ordering;

/// What the result says of a gate that ran with no `outputs` to contain it
/// by; its receipt says `contained = false` and names none.
pub(super) const UNDECLARED: &str = "no outputs were declared by this gate, so it ran outside the sandbox and its receipt says contained = false";

impl Kb {
    /// Run the line through the agent's door. A call that holds the free run
    /// takes the command-line door for a gate that declares no `outputs`
    /// (#1350): the refusal recorded nothing. Says whether it did.
    pub(super) fn run_verb(
        &self,
        request: &mut Request,
        free: bool,
    ) -> Result<(writfold_kb::emit::Output, bool), writfold_kb::error::KbError> {
        let ran = writfold_kb::run_as(request, Some(&self.session));
        match ran {
            Err(_) if free && request.contain.undeclared.load(Ordering::SeqCst) => {
                request.contain.door = writfold_kb::gate::contain::Door::Cli;
                if let Some(w) = &mut request.contain.witness {
                    w.witness = writfold_core::author::Witness::Harness;
                }
                let ran = writfold_kb::run_as(request, Some(&self.session));
                ran.map(|out| (out, true))
            }
            ran => ran.map(|out| (out, false)),
        }
    }
}
