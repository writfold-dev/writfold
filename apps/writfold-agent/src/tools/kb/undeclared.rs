//! A gate with no declared `outputs`, under the free run (#1350).
use super::{Kb, Request};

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
    ) -> Result<(writfold_kb::emit::Output, bool), String> {
        match writfold_kb::run_as(request, Some(&self.session)) {
            Err(why) if free && why.to_string().contains("declares no `outputs`") => {
                request.contain.door = writfold_core::native::run::Door::Cli;
                let ran = writfold_kb::run_as(request, Some(&self.session));
                ran.map(|out| (out, true)).map_err(|why| why.to_string())
            }
            ran => ran.map(|out| (out, false)).map_err(|why| why.to_string()),
        }
    }
}
