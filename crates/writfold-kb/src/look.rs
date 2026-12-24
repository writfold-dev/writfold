//! One observation of a tree for a command (#1228). A command that only
//! reads shares its [`Look`] among its parts: the first that needs a tree's
//! state asks Git, the others get the same answer, so they are all of one
//! pin. A command that writes has none, and every part of it asks Git.
//!
//! A recheck asks Git whatever is shared: [`crate::index::observe`], whose
//! answer replaces the shared one, and the gate subject's snapshot, which
//! keeps its own. Nothing is kept beyond the command's
//! [`crate::workspace::Workspace`].
use crate::error::Result;
use crate::index::Snapshot;
use crate::workspace::{CANCELLED, budgets};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use writfold_runtime::git::{GitExecutable, KbRepository, KbStatus, kb_status};

/// What one command has seen; [`Look::default`] shares nothing.
#[derive(Clone, Debug, Default)]
pub struct Look(Option<Arc<Mutex<Seen>>>);

#[derive(Debug, Default)]
struct Seen {
    statuses: Vec<(Tree, KbStatus)>,
    snapshots: Vec<(Tree, Snapshot)>,
}

/// The question a status answers: of which repository, and which paths.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Tree {
    git_dir: PathBuf,
    work_tree: Option<PathBuf>,
    pathspec: String,
}

impl Tree {
    fn of(reads: KbRepository<'_>, pathspec: &str) -> Self {
        Self {
            git_dir: reads.git_dir.to_path_buf(),
            work_tree: reads.work_tree.map(std::path::Path::to_path_buf),
            pathspec: pathspec.to_owned(),
        }
    }
}

fn put<T>(known: &mut Vec<(Tree, T)>, tree: Tree, value: T) {
    known.retain(|(at, _)| *at != tree);
    known.push((tree, value));
}

impl Look {
    /// For a command that writes nothing into a tree it looks at.
    pub(crate) fn shared() -> Self {
        Self(Some(Arc::default()))
    }

    /// The session-start and pre-tool-use hooks write nothing into the
    /// tree: one observation serves all their parts.
    pub(crate) fn of_hook(event: &str) -> Self {
        match event {
            "session-start" | "pre-tool-use" => Self::shared(),
            _ => Self::default(),
        }
    }

    fn seen(&self) -> Option<MutexGuard<'_, Seen>> {
        let seen = self.0.as_ref()?;
        Some(seen.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The state of the tree: as already seen by this command, else asked.
    pub(crate) fn status(
        &self,
        git: &GitExecutable<'_>,
        reads: KbRepository<'_>,
        pathspec: &str,
    ) -> Result<KbStatus> {
        let tree = Tree::of(reads, pathspec);
        let known = self.seen().and_then(|seen| {
            let found = seen.statuses.iter().find(|(at, _)| *at == tree);
            found.map(|(_, status)| status.clone())
        });
        match known {
            Some(status) => Ok(status),
            None => self.asked(git, reads, pathspec),
        }
    }

    /// The state of the tree, asked of Git now.
    pub(crate) fn asked(
        &self,
        git: &GitExecutable<'_>,
        reads: KbRepository<'_>,
        pathspec: &str,
    ) -> Result<KbStatus> {
        let status = kb_status(git, reads, pathspec, budgets()?, &CANCELLED)?;
        if let Some(mut seen) = self.seen() {
            put(
                &mut seen.statuses,
                Tree::of(reads, pathspec),
                status.clone(),
            );
        }
        Ok(status)
    }

    /// The KB snapshot this command already derived from that state.
    pub(crate) fn snapshot(&self, reads: KbRepository<'_>, pathspec: &str) -> Option<Snapshot> {
        let tree = Tree::of(reads, pathspec);
        let seen = self.seen()?;
        let found = seen.snapshots.iter().find(|(at, _)| *at == tree);
        found.map(|(_, snapshot)| snapshot.clone())
    }

    pub(crate) fn derived(&self, reads: KbRepository<'_>, pathspec: &str, snapshot: &Snapshot) {
        if let Some(mut seen) = self.seen() {
            put(
                &mut seen.snapshots,
                Tree::of(reads, pathspec),
                snapshot.clone(),
            );
        }
    }
}
