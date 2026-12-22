//! The time and where the session stands, for its journal (#849).
use super::CorePolicy;

impl CorePolicy {
    pub(crate) fn now(&self) -> i64 {
        self.clock.unwrap_or_else(writfold_kb::time::now)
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
