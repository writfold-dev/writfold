//! What a child's tree stands on when the operator had uncommitted files: a
//! commit of them, which no branch is to be built on.
use super::{Kid, Trees};
use writfold_harness::id::AgentId;

/// The first line of a snapshot's commit message.
pub const SUBJECT: &str = "writfold snapshot: uncommitted files, DO NOT PUSH";

/// The rest of it.
pub(super) const BODY: &str = "This commit holds files that were not committed when a child agent's tree of its own was made, so that the child sees them. Do not push it, and do not build a branch on it.";

/// The first line of a snapshot's message as earlier releases wrote it.
pub const EARLIER: &str = "writfold: the parent's tree when its child began";

/// What a child with a tree of its own reads with its first result.
pub(super) const NOTE: &str = "you work in a Git worktree of your own, which can hold the operator's uncommitted files. Hand your work in by finishing; do not commit or push from here.";

/// A snapshot and the commit of the operator's it was taken on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub base: String,
    pub head: String,
}

fn of(kid: &Kid) -> Option<Snapshot> {
    kid.problem.is_none().then(|| Snapshot {
        base: kid.base.clone(),
        head: kid.head.clone(),
    })
}

impl Trees {
    /// What `agent`'s own tree stands on: a snapshot, or the operator's
    /// commit itself where nothing was uncommitted.
    pub fn snapshot_of(&self, agent: AgentId) -> Option<Snapshot> {
        self.lock().kids.get(&agent).and_then(of)
    }

    /// Every snapshot of this session.
    pub fn snapshots(&self) -> Vec<Snapshot> {
        let inner = self.lock();
        let all = inner.kids.values().filter_map(of);
        all.filter(|snapshot| snapshot.base != snapshot.head)
            .collect()
    }
}
