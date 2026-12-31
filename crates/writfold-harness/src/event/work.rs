//! What the host and the operator say about work folders (#1293).
pub use crate::tool::Shown;
pub use writfold_core::native::approval::{WorkBy, WorkPlace};

/// One thing asked of the session's work folders. Journaled and replayed
/// like any input.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WorkAsk {
    /// Make `path` a work folder: `--work` or `/work`. `path` is canonical
    /// and `place` is what the host found about it.
    Add {
        path: String,
        place: WorkPlace,
        by: WorkBy,
    },
    /// A kept folder loaded from the operator's own file at session start (#1314).
    Kept {
        tree: String,
        session_tree: String,
        path: String,
        place: WorkPlace,
        write: bool,
    },
    /// `/work drop N`.
    Drop { id: u64 },
    /// A resume found that a work folder no longer leads where it did, or
    /// may no longer be one.
    Gone { path: String },
    /// `/work`.
    List,
}

impl super::Event {
    /// Whether this opens a session or gives it the host's configuration:
    /// what a person says is read against what it set, so none passes it.
    pub(crate) fn opens(&self) -> bool {
        matches!(
            self,
            Self::SessionStart | Self::Resumed | Self::Configure(_)
        )
    }

    /// Whether this is applied before a call that waits is started, and as
    /// soon as it is heard: an event of a person's that may take something
    /// away, or that another such one comes after.
    pub fn goes_first(&self) -> bool {
        matches!(
            self,
            Self::Interrupt { .. }
                | Self::Revoke { .. }
                | Self::Mode(_)
                | Self::AllowOpen { .. }
                | Self::Work(WorkAsk::Drop { .. } | WorkAsk::Gone { .. })
                | Self::Task(super::TaskEvent::Stop { .. })
        )
    }
}
