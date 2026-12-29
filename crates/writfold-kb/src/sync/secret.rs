//! Pre-push guard for `kb sync` (#1778, #1824, #1812):
//!
//! 1. Every commit about to be pushed (to main OR to a held branch) is scanned
//!    with [`crate::write::commit::secret::check_text`]. A hit stops the push
//!    with `held:secret` and publishes nothing.
//! 2. No run with an incomplete `plan set` (`plan-part`, #1812) is pushed.
use crate::error::Result;
use crate::write::commit::secret::{Hit, check_text, machine_secrets};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use writfold_runtime::git::{
    GitExecutable, SyncRepo, kb_sync_cat_file, kb_sync_commit_paths, kb_sync_rev_list,
};

/// Why a push must be held before contacting the remote.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HoldReason {
    Secret { commit: String, hit: Hit },
    PlanPart { run: String, detail: String },
}

/// Scan every commit in `range` (or `HEAD` alone if `base` is `None`) for
/// secrets and cut `plan set` runs before any push.
/// `published_override`: optional commit prefix approved by operator `--publish COMMIT`.
pub fn check_push(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    kb_root: &Path,
    base: Option<&str>,
    published_override: Option<&str>,
    cancelled: &AtomicBool,
) -> Result<Option<HoldReason>> {
    let range = match base {
        Some(anc) => format!("{anc}..HEAD"),
        None => "HEAD".to_owned(),
    };
    let commits = kb_sync_rev_list(git, repo, &range, cancelled)?;
    if commits.is_empty() {
        return Ok(None);
    }
    let machine = machine_secrets();
    let mut touched_runs: BTreeSet<(String, String)> = BTreeSet::new();
    for oid in &commits {
        let skipped =
            published_override.is_some_and(|prefix| !prefix.is_empty() && oid.starts_with(prefix));
        let paths = kb_sync_commit_paths(git, repo, oid, cancelled)?;
        for path in paths {
            if let Some(rp) = crate::layout::split_run_path(&path) {
                touched_runs.insert((rp.id.to_owned(), rp.dir.to_owned()));
            }
            if skipped {
                continue;
            }
            let Ok(bytes) = kb_sync_cat_file(git, repo, oid, &path, cancelled) else {
                continue;
            };
            let text = String::from_utf8_lossy(&bytes);
            if let Some(hit) = check_text(&path, &text, &machine) {
                return Ok(Some(HoldReason::Secret {
                    commit: oid.clone(),
                    hit,
                }));
            }
        }
    }
    for (run_id, run_dir) in touched_runs {
        let (pins, _) = crate::plan::pin::read(kb_root, &run_dir, &run_id);
        let part = crate::plan::pin::part(kb_root, &run_dir, &pins);
        if part.is_part() {
            return Ok(Some(HoldReason::PlanPart {
                run: run_id.clone(),
                detail: part.refusal(&run_id),
            }));
        }
    }
    Ok(None)
}
