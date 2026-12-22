//! The pin, the time and where the session stands, for its journal (#849).
use super::CorePolicy;
use writfold_core::{
    guard::Decision,
    native::policy::judge,
    site::{Basis, Posture},
};
use writfold_harness::site::Verdict;

impl CorePolicy {
    /// The pin as it is now; a refusal naming the change when it moved.
    pub(super) fn pinned(&self) -> Result<(), Verdict> {
        let checked = self.pin.check();
        if judge(checked.fact, Posture::Deny, Basis::NoRules) == Decision::Pass {
            return Ok(());
        }
        let why = checked.why.unwrap_or_else(|| "it could not be read".into());
        Err(Verdict::deny(
            &format!("the policy pinned at session start no longer holds: {why}; dispatch stops"),
            "a person reviews the policy change, then starts a new session to pin it",
        ))
    }

    pub(crate) fn now(&self) -> i64 {
        self.clock.unwrap_or_else(writfold_kb::time::now)
    }

    /// The digest of the policy this session is pinned to; none when no
    /// file declares one.
    pub(crate) fn pin_digest(&self) -> Option<String> {
        (self.pin.len() > 0).then(|| self.pin.digest())
    }

    /// The delivery modes the KB declares.
    pub(crate) fn modes(&self) -> Vec<String> {
        super::bind_site::mode_names(&self.ws.root)
    }

    /// Where the session stands now (#849).
    pub(crate) fn stands(&self) -> crate::journal::Stood {
        let (head, branch) = crate::start::head(&self.cwd);
        crate::journal::Stood {
            tree: crate::sessions::tree_of(&self.cwd),
            run: self.run.clone().unwrap_or_default(),
            head,
            branch,
            policy: self.pin.digest(),
        }
    }
}
