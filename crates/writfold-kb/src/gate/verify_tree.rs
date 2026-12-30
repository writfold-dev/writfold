//! The temporary detached worktree `gate verify` re-runs a receipt in.
//! From the moment its name is chosen, a guard owns it: when the worktree
//! cannot be added, when the re-run fails, when removal fails and when the
//! thread unwinds, the directory and Git's entry for it are removed, and no other entry.
use crate::error::Result;
use crate::tmpdir::Tmp;
use crate::workspace::{CANCELLED, budgets};
use std::path::Path;
use writfold_domain::GitObjectId;
use writfold_runtime::git::{GitExecutable, gate_worktree_add, gate_worktree_remove};

struct Tree<'a, 'g> {
    git: &'a GitExecutable<'g>,
    git_dir: &'a Path,
    dir: Tmp,
    /// Git removed it, with its metadata.
    gone: bool,
}

impl Drop for Tree<'_, '_> {
    fn drop(&mut self) {
        if self.gone {
            return;
        }
        #[expect(
            clippy::let_underscore_must_use,
            reason = "fallback cleanup after Git failed; the caller's result stands"
        )]
        let _ = std::fs::remove_dir_all(self.dir.path());
        if let Ok(budgets) = budgets() {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "fallback cleanup after Git failed; the caller's result stands"
            )]
            let _ =
                gate_worktree_remove(self.git, self.git_dir, self.dir.path(), budgets, &CANCELLED);
        }
    }
}

/// Run `f` in a detached worktree of `commit` made under `base`, and leave
/// neither the directory nor a registered worktree behind on any path.
pub(super) fn with_worktree<T>(
    base: &Path,
    (git, git_dir): (&GitExecutable<'_>, &Path),
    commit: &GitObjectId,
    f: impl FnOnce(&Path) -> Result<T>,
) -> Result<T> {
    with_worktree_named(base, "gate-verify", (git, git_dir), commit, f)
}

/// Like [`with_worktree`], using `prefix` for the temporary directory name.
pub(super) fn with_worktree_named<T>(
    base: &Path,
    prefix: &str,
    (git, git_dir): (&GitExecutable<'_>, &Path),
    commit: &GitObjectId,
    f: impl FnOnce(&Path) -> Result<T>,
) -> Result<T> {
    let mut tree = Tree {
        git,
        git_dir,
        dir: Tmp::reserve_in(base, prefix),
        gone: false,
    };
    gate_worktree_add(
        git,
        git_dir,
        tree.dir.path(),
        commit,
        budgets()?,
        &CANCELLED,
    )?;
    let out = f(tree.dir.path());
    tree.gone = budgets()
        .is_ok_and(|b| gate_worktree_remove(git, git_dir, tree.dir.path(), b, &CANCELLED).is_ok());
    out
}

#[cfg(test)]
mod tests;
