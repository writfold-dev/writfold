//! An approval the operator gave, as the scene and `/approvals` show it.

/// One approval the operator gave: in force for the session, or spent on
/// one call (#547). The digest names the call the box showed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Granted {
    pub id: u64,
    /// Given once, for one call; not revocable, as it is spent.
    pub once: bool,
    /// What it reaches ("network", "no sandbox").
    pub reach: String,
    /// The command's leading words (a session approval), or its subject.
    pub words: String,
    pub digest: String,
}

impl Granted {
    /// The line `/approvals` shows for it.
    pub fn row(&self) -> String {
        format!(
            "{} {} {}: {} {}",
            self.id,
            if self.once { "once   " } else { "session" },
            self.reach,
            self.words,
            self.digest
        )
    }
}
