//! The operations, check closure, and protocol probe shared by the atomic
//! write protocol ([`super`]) and its callers.
use crate::error::Result;
use std::path::Path;
use std::sync::Arc;

/// A named point in the write protocol, after which a fault test may stop
/// the process.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    Locked,
    TempWritten,
    TempSynced,
    Rechecked,
    Published,
    DirSynced,
    Unlocked,
    /// The steps of a commit, after [`Step::COMMIT`].
    Noted,
    Built,
    Indexed,
    Committed,
}

impl Step {
    pub const ALL: [Step; 7] = [
        Step::Locked,
        Step::TempWritten,
        Step::TempSynced,
        Step::Rechecked,
        Step::Published,
        Step::DirSynced,
        Step::Unlocked,
    ];

    /// The steps of a commit, in order: only a KB that commits reaches
    /// them.
    pub const COMMIT: [Step; 4] = [Step::Noted, Step::Built, Step::Indexed, Step::Committed];

    pub fn name(self) -> &'static str {
        match self {
            Step::Locked => "locked",
            Step::TempWritten => "temp-written",
            Step::TempSynced => "temp-synced",
            Step::Rechecked => "rechecked",
            Step::Published => "published",
            Step::DirSynced => "dir-synced",
            Step::Unlocked => "unlocked",
            Step::Noted => "noted",
            Step::Built => "built",
            Step::Indexed => "indexed",
            Step::Committed => "committed",
        }
    }
}

/// Called after each step; production passes [`no_probe`].
pub type Probe = fn(Step);

pub fn no_probe(_: Step) {}

impl Op {
    /// The file or directory the op writes; a check writes none.
    pub fn path(&self) -> Option<&str> {
        match self {
            Op::Create { path, .. }
            | Op::Replace { path, .. }
            | Op::Remove { path, .. }
            | Op::CreateDir { path, .. } => Some(path),
            Op::Check(_) | Op::AbsentPrefix { .. } => None,
        }
    }
}

/// One planned change to the KB, with paths relative to the root.
#[derive(Clone, Debug)]
pub enum Op {
    /// A new file; refused if the path exists.
    Create { path: String, bytes: Vec<u8> },
    /// Replace a file whose current bytes still have this SHA-256 (hex).
    Replace {
        path: String,
        expected: String,
        bytes: Vec<u8>,
    },
    /// Remove a file whose current bytes still have this SHA-256 (hex).
    Remove { path: String, expected: String },
    /// A new directory holding these files (a name ending in `/` is an
    /// empty subdirectory), staged and renamed into place.
    CreateDir {
        path: String,
        files: Vec<(String, Vec<u8>)>,
    },
    /// Refuse when the caller's [`Check`] does: run under the write lock,
    /// in its place among the ops, before any byte is written.
    Check(Check),
    /// Refuse when an entry of `dir` starts with `prefix`.
    AbsentPrefix {
        dir: String,
        prefix: String,
        what: String,
    },
}

/// What a caller looks at again under the write lock, given the KB root:
/// the protocol runs it and knows nothing of what it reads. A check only
/// reads: every op is checked before any is published, and a check that
/// wrote would be a write outside the protocol. The type cannot hold a
/// closure to that, so whoever makes one does.
#[derive(Clone)]
pub struct Check(Arc<Look>);

type Look = dyn Fn(&Path) -> Result<()> + Send + Sync;

impl Check {
    pub fn new(check: impl Fn(&Path) -> Result<()> + Send + Sync + 'static) -> Self {
        Self(Arc::new(check))
    }

    pub(crate) fn run(&self, root: &Path) -> Result<()> {
        (self.0)(root)
    }
}

impl std::fmt::Debug for Check {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        to.write_str("Check")
    }
}
