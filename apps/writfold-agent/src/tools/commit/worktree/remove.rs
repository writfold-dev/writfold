//! `worktree` with `remove: true` (#1738): removes a clean linked worktree
//! of the repository while leaving its branch intact. Refuses dirty worktrees
//! (uncommitted changes or untracked non-ignored files), the main worktree, or
//! any path outside the repository's linked worktrees.
use super::super::git::{Git, Program};
use super::super::plan::{configured, empty};
use super::Worktree;
use std::path::{Path, PathBuf};
use writfold_harness::claim::Claims;
use writfold_harness::event::PlannedCommit;
use writfold_harness::id::AgentId;
use writfold_harness::tool::{Call, Coverage, Outcome, Receipt, Status};
use writfold_harness::wants::Act;

pub(super) struct RemoveAsked {
    pub repository: Option<String>,
    pub path: String,
}

pub(super) fn parse_remove(args: &str) -> Option<RemoveAsked> {
    let value: serde_json::Value = serde_json::from_str(args).ok()?;
    if value.get("remove").and_then(serde_json::Value::as_bool) != Some(true) {
        return None;
    }
    let path = value["path"].as_str().filter(|s| !s.is_empty())?.to_owned();
    let repository = value["repository"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    Some(RemoveAsked { repository, path })
}

fn linked_worktrees(git: &Git, main_top: &Path) -> Result<Vec<PathBuf>, String> {
    let listed = git.run(&["worktree", "list", "--porcelain"])?;
    if !listed.ok {
        return Err(format!("git worktree list failed: {}", listed.err));
    }
    let mut out = Vec::new();
    for line in String::from_utf8_lossy(&listed.out).lines() {
        if let Some(rest) = line.strip_prefix("worktree ") {
            let p = PathBuf::from(rest.trim());
            let canon = std::fs::canonicalize(&p).unwrap_or(p);
            if canon != main_top {
                out.push(canon);
            }
        }
    }
    Ok(out)
}

fn check_clean(program: &Program, target: &Path, bound: std::time::Duration) -> Result<(), String> {
    let wt_git = program.at(target, bound);
    let status = wt_git.run(&["status", "--porcelain", "--untracked-files=normal"])?;
    if !status.ok {
        return Err(format!("git status failed: {}", status.err));
    }
    if !status.line().is_empty() {
        return Err(format!(
            "refused: worktree {} has uncommitted or untracked files; nothing was removed",
            target.display()
        ));
    }
    Ok(())
}

fn resolve_target(top: &Path, named: &str) -> Result<PathBuf, String> {
    let raw = top.join(named);
    std::fs::canonicalize(&raw)
        .map_err(|why| format!("worktree {} cannot be found: {why}", raw.display()))
}

pub(super) fn planned(wt: &Worktree, agent: AgentId, asked: &RemoveAsked) -> PlannedCommit {
    planned_as(wt, agent, asked).unwrap_or_else(empty)
}

fn planned_as(wt: &Worktree, agent: AgentId, asked: &RemoveAsked) -> Result<PlannedCommit, String> {
    let repository = wt.repository(agent, asked.repository.as_deref())?;
    let top = &repository.top;
    let written = wt.written();
    let program = Program::found(wt.env.clone(), &written);
    let mut git = program.at(top, wt.bound);
    let entries = git.silence()?;
    configured(&git, top, &entries)?;
    let target = resolve_target(top, &asked.path)?;
    if target == *top {
        return Err("refused: cannot remove the main repository worktree".to_owned());
    }
    let linked = linked_worktrees(&git, top)?;
    if !linked.iter().any(|p| p == &target) {
        return Err(format!(
            "refused: {} is not a linked worktree of {}",
            target.display(),
            top.display()
        ));
    }
    check_clean(&program, &target, wt.bound)?;
    Ok(PlannedCommit {
        folder: Some(target.display().to_string()),
        branch: None,
        fresh: None,
        parent: None,
        places: Vec::new(),
        files: Vec::new(),
        hooks: Vec::new(),
        barred: None,
        made: None,
        push: None,
        forward: None,
        proposal: None,
    })
}

pub(super) fn execute(
    wt: &Worktree,
    claims: &Claims<'_>,
    call: &Call,
    asked: &RemoveAsked,
) -> Result<Outcome, String> {
    let shown = call
        .commit
        .as_deref()
        .ok_or("the worktree removal was not planned")?;
    if let Some(why) = &shown.barred {
        return Err(why.clone());
    }
    let repository = wt.repository(call.agent, asked.repository.as_deref())?;
    let top = &repository.top;
    let program = Program::found(wt.env.clone(), &wt.written());
    let mut git = program.at(top, wt.bound);
    git.silence()?;
    let target = resolve_target(top, &asked.path)?;
    let linked = linked_worktrees(&git, top)?;
    if !linked.iter().any(|p| p == &target) {
        return Err(format!(
            "refused: {} is not a linked worktree of {}",
            target.display(),
            top.display()
        ));
    }
    check_clean(&program, &target, wt.bound)?;
    let claimed = claims.path(Act::Write, &target)?;
    let target_str = target.display().to_string();
    let said = git.change(&claimed, &["worktree", "remove", "--", &target_str])?;
    if !said.ok {
        return Err(format!("git worktree remove failed: {}", said.err));
    }
    Ok(Outcome {
        pictures: Vec::new(),
        did: Vec::new(),
        status: Status::Ok,
        text: format!("removed worktree {target_str} (its branch stays)"),
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Whole,
            lines: None,
        },
    })
}
