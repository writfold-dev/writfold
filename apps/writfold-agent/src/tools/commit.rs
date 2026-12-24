//! `commit` (#853): one local commit, made by the host because nothing a
//! session runs can write `.git`. Whether it may be made was decided before
//! this runs, by the proved `native::commit::admit` over [`Commit::planned`];
//! this performs it. The Git commands are tested, not proved.
mod git;
mod plan;

use super::failed;
use git::{BOUND, Git, Program, operator_env};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::Duration,
};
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
    /// The Git the host runs, and its environment.
    pub git: Program,
    /// The longest one Git command may take.
    pub bound: Duration,
}

/// Where a session of `tree` can write: its repository's work tree, whose
/// commands write there, and the trees of its children.
fn writable(tree: &Path, trees: &crate::trees::Trees) -> Vec<PathBuf> {
    let tree = std::fs::canonicalize(tree).unwrap_or_else(|_| tree.to_owned());
    let top = (tree.ancestors())
        .find(|at| at.join(".git").exists())
        .unwrap_or(&tree)
        .to_owned();
    let kids = trees.kept_under();
    std::iter::once(top)
        .chain(kids.and_then(|at| std::fs::canonicalize(at).ok()))
        .collect()
}

impl Commit {
    pub fn new(tree: PathBuf, kb: PathBuf, trees: crate::trees::Trees) -> Self {
        Self::with_env(tree, kb, trees, operator_env())
    }

    /// With the operator's environment given.
    pub fn with_env(
        tree: PathBuf,
        kb: PathBuf,
        trees: crate::trees::Trees,
        env: Vec<(OsString, OsString)>,
    ) -> Self {
        let git = Program::found(env, &writable(&tree, &trees));
        Self {
            tree,
            kb,
            trees,
            git,
            bound: BOUND,
        }
    }

    /// What the call would make, as things are now.
    pub fn planned(&self, agent: AgentId, args: &str) -> Option<PlannedCommit> {
        let asked = plan::asked(args)?;
        let at = self.trees.root(agent, &self.tree).ok()?;
        let mut git = self.git.at(&at, self.bound);
        Some(plan::plan(&mut git, &self.kb, &asked))
    }

    /// Make the commit that was shown; the outcome, or why nothing was.
    fn make(&self, call: &Call) -> Result<Outcome, String> {
        let asked = plan::asked(&call.args).ok_or("the arguments are not readable")?;
        let shown = call.commit.as_deref().ok_or("the commit was not planned")?;
        let at = self.trees.root(call.agent, &self.tree)?;
        let mut git = self.git.at(&at, self.bound);
        if let Some(why) = &shown.barred {
            return Err(why.clone());
        }
        let now = plan::plan(&mut git, &self.kb, &asked);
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
