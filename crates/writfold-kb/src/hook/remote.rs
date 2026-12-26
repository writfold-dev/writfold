//! The session-start "behind remote" line: whether the KB clone's branch
//! lags its upstream as last fetched. Local refs only: one `for-each-ref`
//! spawn, never a fetch, so a machine that has not fetched sees what it
//! last knew, and the line says when that was.
use super::start::{Part, late, say};
use crate::error::Result;
use crate::time;
use crate::workspace::Workspace;
use crate::workspace::{CANCELLED, GitTool, Repo, budgets};
use std::path::{Path, PathBuf};
use writfold_runtime::git::start::Programs;
use writfold_runtime::git::{KbRepository, KbUpstream, kb_upstream};

/// `KB is N commits behind origin/main (last fetched …))`,
/// or `None` when it is not behind, has no upstream, HEAD is detached, or
/// anything fails (the hook stays silent about what it cannot tell).
pub fn behind(repo: &Repo, now: i64) -> Result<Option<String>> {
    let Some(branch) = head_branch(&repo.git_dir) else {
        return Ok(None);
    };
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let reads = KbRepository {
        git_dir: &repo.git_dir,
        work_tree: None,
        programs: Programs::Off,
    };
    let upstream = kb_upstream(&git, reads, &branch, budgets()?, &CANCELLED)?;
    Ok(upstream.and_then(|upstream| line(&upstream, fetched(&repo.git_dir), now)))
}

const NO_CLONE: &str =
    "Git did not answer in time, so what this clone is behind or holds unpublished was not read\n";

/// What this clone is behind, and what it holds that is on no other
/// machine (#243): both before the brief, so they are skipped rather than
/// delaying anything when Git is slow.
pub(super) fn clone_parts(parts: &mut Vec<(Part, String)>, ws: &Workspace, now: i64) {
    let Some(repo) = ws.repo.as_ref() else { return };
    let behind = behind(repo, now);
    let mut unread = behind.as_ref().is_err_and(late);
    if let Ok(Some(line)) = behind {
        parts.push((Part::Behind, line));
    }
    match crate::published::asked(repo, &ws.look) {
        Ok(found) => {
            let remote = crate::published::has_remote(repo);
            if let Some(line) = crate::published::line(&found, remote) {
                parts.push((Part::Behind, line));
            }
        }
        Err(error) => unread |= late(&error),
    }
    if unread {
        say(parts, Part::Behind, NO_CLONE);
    }
}

/// The line for an upstream, given when the clone last fetched.
pub fn line(upstream: &KbUpstream, fetched: Option<i64>, now: i64) -> Option<String> {
    if upstream.behind == 0 || upstream.gone {
        return None;
    }
    let n = upstream.behind;
    let commits = if n == 1 { "commit" } else { "commits" };
    let when = fetched.map_or_else(
        || "never fetched".to_owned(),
        |at| format!("last fetched {}, {}", time::stamp(at), ago(now - at)),
    );
    Some(format!(
        "KB is {n} {commits} behind {} ({when})\n",
        upstream.name
    ))
}

/// `3d ago`, `5h ago`, `12m ago`, `just now`.
fn ago(seconds: i64) -> String {
    match seconds {
        s if s >= 86_400 => format!("{}d ago", s / 86_400),
        s if s >= 3_600 => format!("{}h ago", s / 3_600),
        s if s >= 60 => format!("{}m ago", s / 60),
        _ => "just now".into(),
    }
}

/// The branch HEAD names (`refs/heads/…`), read from the file; `None`
/// when detached or unreadable.
fn head_branch(git_dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let target = text.strip_prefix("ref: ")?.trim();
    target.starts_with("refs/heads/").then(|| target.to_owned())
}

/// The newest `FETCH_HEAD` modification time, in this worktree's Git
/// directory or the common one, in seconds since the epoch.
fn fetched(git_dir: &Path) -> Option<i64> {
    let mut dirs: Vec<PathBuf> = vec![git_dir.to_path_buf()];
    if let Ok(common) = std::fs::read_to_string(git_dir.join("commondir")) {
        dirs.push(git_dir.join(common.trim()));
    }
    dirs.iter()
        .filter_map(|d| {
            std::fs::metadata(d.join("FETCH_HEAD"))
                .ok()?
                .modified()
                .ok()
        })
        .filter_map(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .filter_map(|d| i64::try_from(d.as_secs()).ok())
        .max()
}

#[cfg(test)]
mod tests {
    use super::{KbUpstream, line};

    fn upstream(behind: u64, gone: bool) -> KbUpstream {
        KbUpstream {
            name: "origin/main".into(),
            ahead: 2,
            behind,
            gone,
        }
    }

    #[test]
    fn behind_lines() {
        let now = 1_794_393_005;
        assert_eq!(line(&upstream(0, false), Some(now), now), None);
        assert_eq!(line(&upstream(3, true), Some(now), now), None);
        assert_eq!(
            line(&upstream(1, false), None, now).as_deref(),
            Some("KB is 1 commit behind origin/main (never fetched)\n")
        );
        assert_eq!(
            line(&upstream(4, false), Some(now - 3 * 86_400 - 5), now).as_deref(),
            Some(
                "KB is 4 commits behind origin/main (last fetched 2026-11-08T10:30:00Z, 3d ago)\n"
            )
        );
    }
}
