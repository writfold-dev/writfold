//! The time and where the session stands, for its journal (#849).
use super::CorePolicy;

impl CorePolicy {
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
