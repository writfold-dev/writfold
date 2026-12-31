//! Isolated detached-worktree execution for KB-subject gates under
//! `commit = "each-write"` (#1859).
use super::Target;
use super::command::observe;
use crate::error::Result;
use crate::gate::{def, exec, subject};
use crate::workspace::{Workspace, budgets};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use writfold_runtime::git::{KbRepository, kb_status, start::Programs};

/// Local state files snapshotted from the live KB's `<git_dir>/writfold/`
/// into the isolated worktree's `<git_dir>/writfold/` so KB-inspecting gates
/// (such as `flow-health`, which runs `kb check` and `kb guard log`) observe
/// the pre-command local state without sharing the live index or worktree.
const SNAPSHOT_STATE: &[&str] = &["guard-log.jsonl", "current-run", "repos", "config.toml"];

/// Run the gate command and observe `after` (#1859). For a KB-subject gate
/// under `commit = "each-write"`, run in an isolated detached worktree of
/// `before.commit` whenever the live KB work tree is clean and matches
/// `before.commit`, so concurrent `each-write` commits on the live KB branch
/// cannot taint what the command saw or spuriously flip the outcome to
/// `unknown`.
pub(super) fn run_checked(
    (git, ws, subject, definition): (
        &writfold_runtime::git::GitExecutable<'_>,
        &Workspace,
        &subject::Subject,
        &def::Definition,
    ),
    (t, artifacts, patterns): (&Target<'_>, &Path, &[&str]),
    (before, scoped, mut guard): (
        &subject::Snapshot,
        &subject::Scoped,
        Option<crate::gate::contain::Guard<'_>>,
    ),
) -> Result<(exec::Evaluation, subject::Snapshot, bool)> {
    let kb_each_write = subject.kb_runs_prefix.is_some()
        && crate::write::commit::setting(ws) == crate::write::commit::Setting::EachWrite;
    if kb_each_write
        && is_clean_tree(git, subject)
        && let Some(ran) = run_isolated(
            (git, ws, subject, definition),
            (t, artifacts, patterns),
            (before, scoped, &mut guard),
        )?
    {
        return Ok(ran);
    }
    let kb_env = if definition.origin == def::Origin::Kb {
        (Some(ws.root.as_path()), Some(t.rec.id.as_str()))
    } else {
        (None, None)
    };
    let evaluation = exec::run(
        definition,
        &subject.top,
        artifacts,
        (
            t.record.map(|(_, a)| a.id.as_str()),
            t.base.map(|b| b.commit.as_str()),
        ),
        kb_env,
        guard.map(|g| g.holding(before.submodules())).as_ref(),
    );
    let after = observe(git, ws, subject, patterns)?;
    let in_scope = after.commit != before.commit || after.scoped(patterns) != *scoped;
    Ok((evaluation, after, in_scope))
}

fn is_clean_tree(
    git: &writfold_runtime::git::GitExecutable<'_>,
    subject: &subject::Subject,
) -> bool {
    let Ok(budget) = budgets() else {
        return false;
    };
    let repo = KbRepository {
        git_dir: &subject.git_dir,
        work_tree: Some(&subject.top),
        programs: Programs::Off,
    };
    let cancelled = AtomicBool::new(false);
    kb_status(git, repo, ".", budget, &cancelled).is_ok_and(|s| s.dirty.is_empty())
}

fn snapshot_local_state(live_git_dir: &Path, iso_git_dir: &Path) {
    let src_dir = live_git_dir.join("writfold");
    let dst_dir = iso_git_dir.join("writfold");
    if std::fs::create_dir_all(&dst_dir).is_err() {
        return;
    }
    for name in SNAPSHOT_STATE {
        let src = src_dir.join(name);
        if src.is_file() {
            let _ = std::fs::copy(&src, dst_dir.join(name));
        }
    }
}

/// Execute a KB-subject gate against an isolated detached worktree at
/// `before.commit` (#1859). Returns `Ok(None)` if the isolated checkout's
/// scoped digest differs from `before`'s.
fn run_isolated(
    (git, ws, subject, definition): (
        &writfold_runtime::git::GitExecutable<'_>,
        &Workspace,
        &subject::Subject,
        &def::Definition,
    ),
    (t, artifacts, patterns): (&Target<'_>, &Path, &[&str]),
    (before, scoped, guard): (
        &subject::Snapshot,
        &subject::Scoped,
        &mut Option<crate::gate::contain::Guard<'_>>,
    ),
) -> Result<Option<(exec::Evaluation, subject::Snapshot, bool)>> {
    let Some(kb_repo) = ws.repo.as_ref() else {
        return Ok(None);
    };
    let base = kb_repo.git_dir.join("writfold");
    std::fs::create_dir_all(&base)?;
    super::super::verify_tree::with_worktree_named(
        &base,
        "gate-kb",
        (git, &subject.git_dir),
        &before.commit,
        |tree_dir| {
            let iso_git_dir = crate::workspace::find_repo(tree_dir)?
                .map(|r| r.git_dir)
                .unwrap_or_else(|| subject.git_dir.clone());
            snapshot_local_state(&kb_repo.git_dir, &iso_git_dir);
            let iso_subject = subject::Subject {
                top: tree_dir.to_path_buf(),
                git_dir: iso_git_dir,
                name: subject.name.clone(),
                kb_runs_prefix: subject.kb_runs_prefix.clone(),
            };
            let iso_before = observe(git, ws, &iso_subject, patterns)?;
            if iso_before.scoped(patterns) != *scoped {
                return Ok(None);
            }
            let held = guard.take().map(|g| g.holding(iso_before.submodules()));
            let kb_env = if definition.origin == def::Origin::Kb {
                (Some(tree_dir), Some(t.rec.id.as_str()))
            } else {
                (None, None)
            };
            let evaluation = exec::run(
                definition,
                &iso_subject.top,
                artifacts,
                (
                    t.record.map(|(_, a)| a.id.as_str()),
                    t.base.map(|b| b.commit.as_str()),
                ),
                kb_env,
                held.as_ref(),
            );
            let iso_after = observe(git, ws, &iso_subject, patterns)?;
            let in_scope =
                iso_after.commit != iso_before.commit || iso_after.scoped(patterns) != *scoped;
            Ok(Some((evaluation, iso_after, in_scope)))
        },
    )
}
