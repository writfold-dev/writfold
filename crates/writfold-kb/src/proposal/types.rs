//! Data types for pending and settled proposals across the local and tracked stores (#1780).
use super::Proposal;
use super::records::ActRecord;
use crate::author::Stamp;
use crate::write::Write;
use std::path::{Path, PathBuf};

/// `propose`: a `record` call to queue.
#[derive(Clone, Debug)]
pub struct Propose {
    pub write: Write,
    /// `--session`, else `$WRITFOLD_SESSION` (read by the CLI).
    pub session: Option<String>,
    /// `--run`, else the current-run pointer.
    pub run: Option<String>,
    /// `--tracked` or `--local`; `None`: tracked when `.writfold/kb.toml` sets
    /// `proposals = "tracked"` or the legacy `.tracked` marker exists.
    pub store: Option<Store>,
}

#[derive(Clone, Debug)]
pub enum ProposalVerb {
    Propose(Box<Propose>),
    /// `propose alias TARGET --phrase P` (#22).
    Alias(Box<super::ProposeAlias>),
    /// `propose flow ID --from FILE [--reason TEXT]` (#1888).
    Flow(Box<super::ProposeFlow>),
    List,
    Show {
        id: String,
    },
    Accept {
        id: String,
    },
    Drop {
        id: String,
    },
}

/// Which store a copy lives in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Store {
    Local,
    Tracked,
}

impl Store {
    pub fn label(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Tracked => "tracked",
        }
    }
}

/// One call copy on disk (local file, tracked `<id>.json`, or legacy tracked).
#[derive(Clone, Debug)]
pub struct Copy {
    pub store: Store,
    pub file: PathBuf,
    pub proposal: Proposal,
}

/// One proposing act file on disk.
#[derive(Clone, Debug)]
pub struct ActFile {
    pub store: Store,
    pub file: PathBuf,
    pub act: ActRecord,
}

/// A pending proposal: the call with earliest act metadata, every copy and act.
#[derive(Clone, Debug)]
pub struct Pending {
    pub proposal: Proposal,
    pub copies: Vec<Copy>,
    pub acts: Vec<ActFile>,
}

/// A settled proposal (held in `.writfold/proposals/` with its settlement).
#[derive(Clone, Debug)]
pub struct Settled {
    pub proposal: Proposal,
    pub acts: Vec<ActFile>,
    pub settlement: super::records::Settlement,
    pub file: PathBuf,
}

/// What files `save_tracked` created (paths relative to KB root, for committing).
#[derive(Clone, Debug)]
pub struct SavedTracked {
    pub saved: super::Saved,
    pub call_file: PathBuf,
    pub act_file: PathBuf,
    pub created_rel: Vec<String>,
}

impl Pending {
    /// `tracked` when any copy is tracked, else `local`.
    pub fn store(&self) -> Store {
        if self.copies.iter().any(|c| c.store == Store::Tracked) {
            Store::Tracked
        } else {
            Store::Local
        }
    }

    /// The file shown for the proposal: a tracked copy first, else the local one.
    pub fn file(&self) -> Option<&Path> {
        let store = self.store();
        self.copies
            .iter()
            .find(|c| c.store == store)
            .map(|c| c.file.as_path())
    }

    /// Every proposer act record (from tracked `.by-*` files and local copies).
    pub fn act_records(&self) -> Vec<ActRecord> {
        if !self.acts.is_empty() {
            return self.acts.iter().map(|a| a.act.clone()).collect();
        }
        self.copies
            .iter()
            .map(|c| ActRecord {
                id: c.proposal.id.clone(),
                author: Stamp::unwitnessed(),
                session: c.proposal.session.clone(),
                run: c.proposal.run.clone(),
                created: c.proposal.created.clone(),
            })
            .collect()
    }

    /// Whether any act or copy was made by `session` (`None`: with no session).
    pub fn of_session(&self, session: Option<&str>) -> bool {
        if !self.acts.is_empty() {
            return self
                .acts
                .iter()
                .any(|a| a.act.session.as_deref() == session);
        }
        self.copies
            .iter()
            .any(|c| c.proposal.session.as_deref() == session)
    }

    /// Whether any act or copy names `run`.
    pub fn of_run(&self, run: &str) -> bool {
        self.acts.iter().any(|a| a.act.run.as_deref() == Some(run))
            || self
                .copies
                .iter()
                .any(|c| c.proposal.run.as_deref() == Some(run))
    }
}
