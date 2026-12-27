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
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use writfold_domain::GitObjectId;
use writfold_runtime::git::start::{Programs, may_name};
use writfold_runtime::git::{
    GateEntry, GitExecutable, IndexEntry, KbRepository, KbStatus, gate_index, gate_ls_tree,
    kb_status,
};

/// What one command has seen; [`SharedLook::default`] shares no status, only
/// content-verified immutable objects (commit trees and index files whose
/// on-disk bytes match their SHA-256).
#[derive(Clone, Debug, Default)]
pub struct SharedLook {
    held: Option<Arc<Mutex<HeldStates>>>,
    verified: Arc<Mutex<VerifiedStates>>,
}

#[derive(Debug, Default)]
struct HeldStates {
    statuses: Vec<(LookedTree, KbStatus)>,
    snapshots: Vec<(LookedTree, Snapshot)>,
}

#[derive(Debug, Default)]
struct VerifiedStates {
    trees: Vec<(PathBuf, GitObjectId, Vec<GateEntry>)>,
    indexes: Vec<(PathBuf, [u8; 32], Vec<IndexEntry>)>,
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
        Self {
            held: Some(Arc::default()),
            verified: Arc::default(),
        }
    }

    /// A reading view that keeps this command's content-verified tree and
    /// index caches while sharing fresh `git status` reads among its parts
    /// (#1760).
    pub(crate) fn with_shared_statuses(&self) -> Self {
        Self {
            held: Some(Arc::default()),
            verified: self.verified.clone(),
        }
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
        let seen = self.held.as_ref()?;
        Some(seen.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The tree of immutable commit `commit` in `git_dir`, cached by its
    /// object ID for the lifetime of this command (#1760).
    pub(crate) fn ls_tree(
        &self,
        git: &GitExecutable<'_>,
        git_dir: &Path,
        commit: &GitObjectId,
    ) -> Result<Vec<GateEntry>> {
        {
            let seen = self.verified.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((_, _, entries)) =
                (seen.trees.iter()).find(|(dir, oid, _)| dir.as_path() == git_dir && oid == commit)
            {
                return Ok(entries.clone());
            }
        }
        let entries = gate_ls_tree(git, git_dir, commit, budgets()?, &CANCELLED)?;
        let mut seen = self.verified.lock().unwrap_or_else(PoisonError::into_inner);
        seen.trees
            .push((git_dir.to_path_buf(), commit.clone(), entries.clone()));
        Ok(entries)
    }

    /// The index entries of `reads`, cached only while `git_dir/index` has
    /// the exact same SHA-256 bytes (#1760). Any index write changes the
    /// digest and forces a fresh `git ls-files`.
    pub(crate) fn index_entries(
        &self,
        git: &GitExecutable<'_>,
        reads: KbRepository<'_>,
    ) -> Result<Vec<IndexEntry>> {
        let digest = index_digest(reads.git_dir);
        if let Some(digest) = digest {
            let seen = self.verified.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((_, _, entries)) = (seen.indexes.iter())
                .find(|(dir, sha, _)| dir.as_path() == reads.git_dir && *sha == digest)
            {
                return Ok(entries.clone());
            }
        }
        let entries = gate_index(git, reads, budgets()?, &CANCELLED)?;
        if let Some(digest) = digest {
            let mut seen = self.verified.lock().unwrap_or_else(PoisonError::into_inner);
            seen.indexes
                .retain(|(dir, _, _)| dir.as_path() != reads.git_dir);
            seen.indexes
                .push((reads.git_dir.to_path_buf(), digest, entries.clone()));
        }
        Ok(entries)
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

/// SHA-256 of `git_dir/index` bytes; `None` if absent or unreadable (so the
/// caller falls back to an uncached `git ls-files`).
fn index_digest(git_dir: &Path) -> Option<[u8; 32]> {
    let bytes = crate::files::whole(git_dir.join("index")).ok()?;
    let hash = Sha256::digest(&bytes);
    let mut out = [0u8; 32];
    out.copy_from_slice(&hash);
    Some(out)
}
