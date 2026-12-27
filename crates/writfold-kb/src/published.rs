//! Whether this clone's KB records exist anywhere but here (`kb.published`,
//! #243, RFC 2026-11-29-run-records). Law U over the clone's records: an
//! uncommitted file or a commit not on the upstream is a witness; a branch
//! that tracks nothing holds at least its own tip; an upstream that cannot
//! be read is unknown, never published. The fact is the proved
//! [`published_fact`]; reading Git and the wording are tested here.
//!
//! One `status --porcelain=v2 --branch` spawn, local refs only: nothing is
//! fetched, so "on the upstream" means as last fetched or pushed. Files Git
//! ignores and stashes are declared out of the universe.
use crate::workspace::look::SharedLook;
use crate::workspace::{GitTool, Repo};
use writfold_core::guard::Fact;
use writfold_core::guard::require::{Upstream, published_fact};
use writfold_runtime::git::KbStatus;
use writfold_runtime::gitconfig;

/// What the clone holds that may be on no other machine.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Publication {
    pub upstream: Upstream,
    /// The upstream's short name, when one is configured.
    pub name: Option<String>,
    pub ahead: u64,
    /// Uncommitted files under the KB root (modified, added, deleted or untracked).
    pub files: u64,
    /// Run directories whose `manifest.json` was never committed, oldest first.
    pub runs: Vec<String>,
}

impl Publication {
    fn unreadable() -> Self {
        Self {
            upstream: Upstream::Unreadable,
            name: None,
            ahead: 0,
            files: 0,
            runs: Vec::new(),
        }
    }

    /// The proved fact.
    pub fn fact(&self) -> Fact {
        published_fact(self.upstream, self.ahead, self.files)
    }
}

/// Read the clone's publication state; any failure reads as unreadable.
pub(crate) fn read(repo: &Repo, look: &SharedLook) -> Publication {
    asked(repo, look).unwrap_or_else(|_| Publication::unreadable())
}

/// [`read`], with why it failed.
pub(crate) fn asked(repo: &Repo, look: &SharedLook) -> crate::error::Result<Publication> {
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let status = look.tree_state(&git, repo.reads(), repo.pathspec())?;
    Ok(of_status(&status, &repo.prefix))
}

/// The publication state a status shows, for a KB at `prefix` in its work tree.
pub fn of_status(status: &KbStatus, prefix: &str) -> Publication {
    let upstream = if status.head.is_none() || status.branch.is_none() {
        Upstream::Unreadable
    } else if status.ab.is_some() {
        Upstream::Tracked
    } else {
        Upstream::Absent
    };
    let mut runs: Vec<String> = status
        .dirty
        .iter()
        .filter_map(|d| {
            let rest = d.path.strip_prefix(prefix)?.strip_prefix("runs/")?;
            let (id, file) = rest.split_once('/')?;
            (file == "manifest.json").then(|| id.to_owned())
        })
        .collect();
    runs.sort();
    runs.dedup();
    Publication {
        upstream,
        name: status.upstream.clone(),
        ahead: status.ab.map_or(0, |(a, _)| a),
        files: u64::try_from(status.dirty.len()).unwrap_or(u64::MAX),
        runs,
    }
}

fn plural(n: u64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// What is held here only, as one clause: `3 commits not on origin/main and
/// 5 uncommitted files (2 run directories never committed)`.
pub fn held(p: &Publication) -> String {
    let mut parts = Vec::new();
    if p.ahead > 0 {
        let on = p.name.as_deref().unwrap_or("the upstream");
        parts.push(format!(
            "{} not on {on}",
            plural(p.ahead, "commit", "commits")
        ));
    }
    if p.files > 0 {
        let mut files = plural(p.files, "uncommitted file", "uncommitted files");
        if !p.runs.is_empty() {
            let n = u64::try_from(p.runs.len()).unwrap_or(u64::MAX);
            files.push_str(&format!(
                " ({} never committed)",
                plural(n, "run directory", "run directories")
            ));
        }
        parts.push(files);
    }
    parts.join(" and ")
}

/// `Oldest: run-…, created 2026-11-02.`, when a run directory was never committed.
fn oldest(p: &Publication) -> String {
    p.runs.first().map_or_else(String::new, |run| {
        let created = run
            .strip_prefix("run-")
            .and_then(|s| s.get(..8))
            .filter(|d| d.bytes().all(|b| b.is_ascii_digit()))
            .map(|d| format!(", created {}-{}-{}", &d[..4], &d[4..6], &d[6..]));
        format!(" Oldest: {run}{}.", created.unwrap_or_default())
    })
}

/// The session-start line, or `None` when published, when it cannot be
/// told, or (with no upstream) when the clone has no remote at all.
pub fn line(p: &Publication, has_remote: bool) -> Option<String> {
    match p.fact() {
        Fact::Met | Fact::Unknown => None,
        Fact::Unmet if p.upstream == Upstream::Absent => has_remote.then(|| {
            let files = if p.files > 0 {
                format!(" and {}", held(&Publication { ahead: 0, ..p.clone() }))
            } else {
                String::new()
            };
            format!(
                "KB branch tracks no upstream: its commits{files} exist on this machine only until you push it (git push -u).{}\n",
                oldest(p)
            )
        }),
        Fact::Unmet => Some(format!(
            "KB has {}; they exist on this machine only until you commit and push.{}\n",
            held(p),
            oldest(p)
        )),
    }
}

/// Whether the clone's Git configuration names any remote.
pub fn has_remote(repo: &Repo) -> bool {
    let mut dirs = vec![repo.git_dir.clone()];
    if let Ok(common) = crate::files::text(repo.git_dir.join("commondir")) {
        dirs.push(repo.git_dir.join(common.trim()));
    }
    dirs.iter().any(|dir| {
        crate::files::text(gitconfig::file(dir))
            .is_ok_and(|config| !gitconfig::read(&config).remotes().is_empty())
    })
}

#[cfg(test)]
mod tests;
