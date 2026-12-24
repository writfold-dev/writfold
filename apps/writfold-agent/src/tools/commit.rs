//! `commit` (#853): one local commit, made by the host because nothing a
//! session runs can write `.git`. Whether it may be made was decided before
//! this runs, by the proved `native::commit::admit` over [`Commit::planned`];
//! this performs it. The Git commands are tested, not proved.
mod git;
mod plan;

use super::failed;
use git::{Git, operator_env};
use std::{ffi::OsString, path::PathBuf};
use writfold_harness::{
    event::PlannedCommit,
    id::AgentId,
    tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool},
};

pub struct Commit {
    pub tree: PathBuf,
    pub kb: PathBuf,
    /// Where each child works (#526).
    pub trees: crate::trees::Trees,
    /// The environment Git runs in.
    pub env: Vec<(OsString, OsString)>,
}

impl Commit {
    pub fn new(tree: PathBuf, kb: PathBuf, trees: crate::trees::Trees) -> Self {
        Self {
            tree,
            kb,
            trees,
            env: operator_env(),
        }
    }

    /// What the call would make, as things are now.
    pub fn planned(&self, agent: AgentId, args: &str) -> Option<PlannedCommit> {
        let asked = plan::asked(args)?;
        let at = self.trees.root(agent, &self.tree).ok()?;
        let git = Git {
            at: &at,
            env: &self.env,
        };
        Some(plan::plan(&git, &self.kb, &asked))
    }

    /// Make the commit that was shown; the outcome, or why nothing was.
    fn make(&self, call: &Call) -> Result<Outcome, String> {
        let asked = plan::asked(&call.args).ok_or("the arguments are not readable")?;
        let shown = call.commit.as_deref().ok_or("the commit was not planned")?;
        let at = self.trees.root(call.agent, &self.tree)?;
        let git = Git {
            at: &at,
            env: &self.env,
        };
        if let Some(why) = &shown.barred {
            return Err(why.clone());
        }
        let now = plan::plan(&git, &self.kb, &asked);
        if now != *shown {
            return Err(now.barred.unwrap_or_else(|| {
                "HEAD or the files changed since this commit was shown; call commit again"
                    .to_owned()
            }));
        }
        let done = |said: git::Said, step: &str| {
            if said.ok {
                Ok(())
            } else {
                Err(format!("git {step} failed: {}", said.err))
            }
        };
        if let (Some(_), Some(branch)) = (shown.fresh, &shown.branch) {
            done(git.run(&["switch", "-q", "-c", branch])?, "switch")?;
        }
        let files: Vec<&str> = shown.files.iter().map(|(path, _)| path.as_str()).collect();
        // A file already removed from the index has nothing to add.
        let mut staged = vec!["add", "-A", "--"];
        for path in &files {
            let there = std::fs::symlink_metadata(at.join(path)).is_ok()
                || git.run(&["ls-files", "--error-unmatch", "--", path])?.ok;
            if there {
                staged.push(path);
            }
        }
        if staged.len() > 3 {
            done(git.run(&staged)?, "add")?;
        }
        let mut commit = vec!["commit", "-q", "--no-verify", "-F", "-", "--"];
        commit.extend(&files);
        done(git.fed(&commit, &asked.message)?, "commit")?;
        self.result(&git, shown, &files)
    }

    /// Read the new commit back: it is complete only when it holds exactly
    /// the files that were shown.
    fn result(&self, git: &Git, shown: &PlannedCommit, files: &[&str]) -> Result<Outcome, String> {
        let head = git.run(&["rev-parse", "HEAD"])?.line();
        if shown.parent.as_ref() == Some(&head) {
            return Err("git made no commit".to_owned());
        }
        let short = git.run(&["rev-parse", "--short", "HEAD"])?.line();
        let subject = git.run(&["log", "-1", "--format=%s"])?.line();
        let prefix = git.run(&["rev-parse", "--show-prefix"])?.line();
        let held = git.run(&[
            "diff-tree",
            "-r",
            "--root",
            "--no-commit-id",
            "--no-renames",
            "--numstat",
            "-z",
            "HEAD",
        ])?;
        let mut expected: Vec<String> =
            files.iter().map(|path| format!("{prefix}{path}")).collect();
        expected.sort();
        let (mut added, mut removed) = (0_u64, 0_u64);
        let mut committed = Vec::new();
        for row in held.fields() {
            let mut parts = row.splitn(3, '\t');
            // A binary file has `-` for both counts.
            let mut count = |total: u64| {
                let lines = parts.next().and_then(|part| part.parse::<u64>().ok());
                total.saturating_add(lines.unwrap_or(0))
            };
            (added, removed) = (count(added), count(removed));
            committed.extend(parts.next().map(str::to_owned));
        }
        committed.sort();
        let exact = committed == expected;
        let count = committed.len();
        let mut text = format!(
            "{short} {subject}\n{count} file{} · +{added} -{removed} · {}",
            if count == 1 { "" } else { "s" },
            committed.join(", ")
        );
        if !shown.hooks.is_empty() {
            text.push_str(&format!("\nhooks not run: {}", shown.hooks.join(", ")));
        }
        let parent =
            (shown.parent.as_deref()).map_or("none".to_owned(), |id| id.chars().take(7).collect());
        let branch = shown.branch.as_deref().unwrap_or("a detached HEAD");
        text.push_str(&format!("\non {branch} · parent {parent}"));
        if !exact {
            text.push_str("\nthe commit does not hold exactly the files that were shown");
        }
        Ok(Outcome {
            did: Vec::new(),
            status: Status::Ok,
            text,
            receipt: Receipt {
                record: None,
                source: Some(format!("commit:{short}")),
                coverage: if exact {
                    Coverage::Whole
                } else {
                    Coverage::Unknown
                },
                lines: None,
            },
        })
    }
}

impl Tool for Commit {
    fn name(&self) -> &'static str {
        "commit"
    }

    fn kind(&self) -> Kind {
        Kind::Commit
    }

    fn run(&self, call: &Call, progress: &mut dyn FnMut(&str)) -> Outcome {
        let outcome = self
            .make(call)
            .unwrap_or_else(|why| failed(format!("nothing committed: {why}")));
        progress(&outcome.text);
        outcome
    }
}

#[cfg(test)]
mod tests;
