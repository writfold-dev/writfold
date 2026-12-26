//! One observation of a tree for a command (#1228). A command that only
//! reads shares its [`SharedLook`] among its parts: the first that needs a tree's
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
use writfold_runtime::git::start::{Programs, may_name};
use writfold_runtime::git::{GitExecutable, KbRepository, KbStatus, kb_status};

/// What one command has seen; [`SharedLook::default`] shares nothing.
#[derive(Clone, Debug, Default)]
pub struct SharedLook(Option<Arc<Mutex<HeldStates>>>);

#[derive(Debug, Default)]
struct HeldStates {
    statuses: Vec<(LookedTree, KbStatus)>,
    snapshots: Vec<(LookedTree, Snapshot)>,
}

/// The question a status answers: of which repository, and which paths.
#[derive(Clone, Debug, Eq, PartialEq)]
struct LookedTree {
    git_dir: PathBuf,
    work_tree: Option<PathBuf>,
    pathspec: String,
    /// What filters did to the answer.
    programs: Programs,
}

impl LookedTree {
    fn of(reads: KbRepository<'_>, pathspec: &str) -> Self {
        Self {
            git_dir: reads.git_dir.to_path_buf(),
            work_tree: reads.work_tree.map(std::path::Path::to_path_buf),
            pathspec: pathspec.to_owned(),
            // With nothing to switch off, both answers are the same one.
            programs: match may_name(reads.git_dir) {
                true => reads.programs,
                false => Programs::Off,
            },
        }
    }
}

fn replace_held<T>(known: &mut Vec<(LookedTree, T)>, tree: LookedTree, value: T) {
    known.retain(|(at, _)| *at != tree);
    known.push((tree, value));
}

impl SharedLook {
    /// For a command that writes nothing into a tree it looks at.
    pub(crate) fn for_reading_command() -> Self {
        Self(Some(Arc::default()))
    }

    /// The session-start and pre-tool-use hooks write nothing into the
    /// tree: one observation serves all their parts.
    pub(crate) fn for_hook_event(event: &str) -> Self {
        match event {
            "session-start" | "pre-tool-use" => Self::for_reading_command(),
            _ => Self::default(),
        }
    }

    fn held_state(&self) -> Option<MutexGuard<'_, HeldStates>> {
        let seen = self.0.as_ref()?;
        Some(seen.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The state of the tree: as already seen by this command, else asked.
    pub(crate) fn tree_state(
        &self,
        git: &GitExecutable<'_>,
        reads: KbRepository<'_>,
        pathspec: &str,
    ) -> Result<KbStatus> {
        let tree = LookedTree::of(reads, pathspec);
        let known = self.held_state().and_then(|seen| {
            let found = seen.statuses.iter().find(|(at, _)| *at == tree);
            found.map(|(_, status)| status.clone())
        });
        match known {
            Some(status) => Ok(status),
            None => self.tree_state_now(git, reads, pathspec),
        }
    }

    /// The state of the tree, asked of Git now.
    pub(crate) fn tree_state_now(
        &self,
        git: &GitExecutable<'_>,
        reads: KbRepository<'_>,
        pathspec: &str,
    ) -> Result<KbStatus> {
        let status = kb_status(git, reads, pathspec, budgets()?, &CANCELLED)?;
        if let Some(mut seen) = self.held_state() {
            replace_held(
                &mut seen.statuses,
                LookedTree::of(reads, pathspec),
                status.clone(),
            );
        }
        Ok(status)
    }

    /// The KB snapshot this command already derived from that state.
    pub(crate) fn pin_held(&self, reads: KbRepository<'_>, pathspec: &str) -> Option<Snapshot> {
        let tree = LookedTree::of(reads, pathspec);
        let seen = self.held_state()?;
        let found = seen.snapshots.iter().find(|(at, _)| *at == tree);
        found.map(|(_, snapshot)| snapshot.clone())
    }

    pub(crate) fn hold_pin(&self, reads: KbRepository<'_>, pathspec: &str, snapshot: &Snapshot) {
        if let Some(mut seen) = self.held_state() {
            replace_held(
                &mut seen.snapshots,
                LookedTree::of(reads, pathspec),
                snapshot.clone(),
            );
        }
    }
}
