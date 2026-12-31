//! `commit` (#853): one local commit, made by the host because nothing a
//! session runs can write `.git`. Whether it may be made was decided before
//! this runs, by the proved `native::commit::admit` over [`Commit::planned`];
//! this performs it. The Git commands are tested, not proved.
mod apart;
mod forward;
mod git;
pub mod merge;
mod plan;
pub mod provenance;
mod push;
mod worktree;
pub use forward::Forward;
pub use merge::Merge;
pub use provenance::Context as ProvenanceContext;
pub use push::Push;
pub use worktree::Worktree;

use super::failed;
use git::{BOUND, Git, Program, operator_env};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::Duration,
};
use writfold_harness::claim::{Claimed, Claims};
use writfold_harness::wants::{Places, Wants};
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
    /// The work folders (#1293): each is committed to as the tree is.
    pub work: crate::work::Folders,
    /// The operator's environment, which Git is found in.
    pub env: Vec<(OsString, OsString)>,
    /// The longest one Git command may take.
    pub bound: Duration,
    /// Optional session provenance context for recording commit seals (#1405).
    pub provenance: Option<provenance::Context>,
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

/// Admit the ref preimage against `now_parent` via `native::change::cell::admit_cell`.
fn admit_commit_tip(shown_parent: Option<&str>, now_parent: Option<&str>) -> bool {
    use writfold_core::native::change::Held;
    use writfold_core::native::change::cell::{
        CellAdmit, CellStanding, CellWant, Rule, admit_cell,
    };
    let tag = |s: &str| u64::from_str_radix(s.get(..16).unwrap_or(s), 16).unwrap_or(0);
    let (want, standing) = match (shown_parent, now_parent) {
        (None, None) => (CellWant::Absent, CellStanding::Absent),
        (None, Some(_)) => (CellWant::Absent, CellStanding::Moved),
        (Some(w), None) => (CellWant::Digest(tag(w)), CellStanding::Absent),
        (Some(w), Some(n)) => (
            CellWant::Digest(tag(w)),
            CellStanding::Stands {
                digest: tag(n),
                held: Held::Named(0),
                generation: 0,
            },
        ),
    };
    admit_cell(true, want, Rule::Put, standing) == CellAdmit::Admit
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
        Self {
            tree,
            kb,
            trees,
            work: crate::work::Folders::default(),
            env,
            bound: BOUND,
            provenance: None,
        }
    }

    /// The Git to run now: one no session can write, a work folder too.
    fn program(&self) -> Program {
        let mut places = writable(&self.tree, &self.trees);
        places.extend(self.work.list());
        Program::found(self.env.clone(), &places)
    }

    /// Where a call commits: the work folder its absolute paths lie in,
    /// else the agent's tree.
    fn place_of(
        &self,
        agent: AgentId,
        asked: &plan::Asked,
    ) -> Result<(PathBuf, Option<PathBuf>), String> {
        let folder = asked.paths.iter().find_map(|path| self.work.named(path));
        match folder {
            Some(folder) => Ok((folder.clone(), Some(folder))),
            None => Ok((self.trees.root(agent, &self.tree)?, None)),
        }
    }

    /// The KB as a commit in `folder` reads it. One that is the session's
    /// tree is the tree's own files, in a work folder inside it too: none of
    /// them is reserved there that is not in the tree (#1337).
    fn kb_of<'a>(&'a self, folder: Option<&'a PathBuf>) -> &'a Path {
        let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        let tree = real(&self.tree);
        match folder {
            Some(folder) if real(&self.kb) == tree && real(folder).starts_with(&tree) => folder,
            _ => &self.kb,
        }
    }

    /// What the call would make, as things are now.
    pub fn planned(&self, agent: AgentId, args: &str) -> Option<PlannedCommit> {
        let asked = plan::asked(args)?;
        let (at, folder) = self.place_of(agent, &asked).ok()?;
        let program = self.program();
        let mut git = program.at(&at, self.bound);
        Some(self.plan_in(&mut git, agent, folder, &asked))
    }

    fn plan_in(
        &self,
        git: &mut Git,
        agent: AgentId,
        folder: Option<PathBuf>,
        asked: &plan::Asked,
    ) -> PlannedCommit {
        let own = match folder {
            None => self.trees.snapshot_of(agent),
            Some(_) => None,
        };
        // A branch of a child's own tree starts below what the tree stands on.
        let since = match (&own, &asked.branch) {
            (Some(snapshot), Some(_)) => snapshot.head.as_str(),
            _ => "HEAD",
        };
        let mut plan = plan::plan_since(git, self.kb_of(folder.as_ref()), asked, since);
        match own {
            Some(snapshot) => {
                apart::planned(git, &mut plan, &snapshot, asked.branch.is_some());
            }
            None if asked.branch.is_some() && plan.parent.is_some() && plan.barred.is_none() => {
                plan.barred = apart::unmarked(git, "HEAD").err();
            }
            None => {}
        }
        plan.folder = folder.map(|folder| folder.display().to_string());
        if agent != AgentId::MAIN {
            plan::for_a_child(&mut plan.barred);
        }
        plan
    }

    /// Make the commit that was shown; the outcome, or why nothing was.
    fn make(&self, claimed: &Claimed, call: &Call) -> Result<Outcome, String> {
        let asked = plan::asked(&call.args).ok_or("the arguments are not readable")?;
        let shown = call.commit.as_deref().ok_or("the commit was not planned")?;
        let (at, folder) = self.place_of(call.agent, &asked)?;
        let program = self.program();
        let mut git = program.at(&at, self.bound);
        if let Some(why) = &shown.barred {
            return Err(why.clone());
        }
        let apart = folder.is_none() && self.trees.snapshot_of(call.agent).is_some();
        let now = self.plan_in(&mut git, call.agent, folder, &asked);
        if !admit_commit_tip(shown.parent.as_deref(), now.parent.as_deref()) || now != *shown {
            return Err(now.barred.unwrap_or_else(|| {
                "HEAD or the files changed since this commit was shown; call commit again"
                    .to_owned()
            }));
        }
        let files: Vec<&str> = shown.files.iter().map(|(path, _)| path.as_str()).collect();
        if apart && let (Some(branch), Some(parent)) = (&asked.branch, &shown.parent) {
            let what = (parent.as_str(), branch.as_str(), asked.message.as_str());
            let snapshots = self.trees.snapshots();
            let made = apart::commit(&mut git, claimed, what, &files, &snapshots)?;
            let mut done = self.result(&git, &at, shown, &files, &made)?;
            done.text.push_str(
                "\nthe branch holds this commit alone; your tree stays where it was, and your work is still handed in by finishing",
            );
            return Ok(done);
        }
        let done = |said: git::Said, step: &str| {
            if said.ok {
                Ok(())
            } else {
                Err(format!("git {step} failed: {}", said.err))
            }
        };
        if let (Some(_), Some(branch)) = (shown.fresh, &shown.branch) {
            done(
                git.change(claimed, &["switch", "-q", "-c", branch])?,
                "switch",
            )?;
        }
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
            done(git.change(claimed, &staged)?, "add")?;
        }
        let mut commit = vec!["commit", "-q", "--no-verify", "-F", "-", "--"];
        commit.extend(&files);
        done(git.fed(claimed, &commit, &asked.message)?, "commit")?;
        self.result(&git, &at, shown, &files, "HEAD")
    }

    /// Read the new commit back: it is complete only when it holds exactly
    /// the files that were shown.
    fn result(
        &self,
        git: &Git,
        at: &Path,
        shown: &PlannedCommit,
        files: &[&str],
        commit: &str,
    ) -> Result<Outcome, String> {
        let head = git.run(&["rev-parse", commit])?.line();
        if shown.parent.as_ref() == Some(&head) {
            return Err("git made no commit".to_owned());
        }
        let short = git.run(&["rev-parse", "--short", commit])?.line();
        let subject = git.run(&["log", "-1", "--format=%s", commit])?.line();
        let prefix = git.run(&["rev-parse", "--show-prefix"])?.line();
        let held = git.run(&[
            "diff-tree",
            "-r",
            "--root",
            "--no-commit-id",
            "--no-renames",
            "--numstat",
            "-z",
            commit,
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
        if let Some(ctx) = &self.provenance
            && let Some(prov_path) =
                provenance::record_seal(ctx, &self.kb, git, at, &head, &committed)
        {
            text.push_str(&format!("\nprovenance: {prov_path}"));
        }
        Ok(Outcome {
            pictures: Vec::new(),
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

    fn effects(&self, _: AgentId, want: &Call, _: &dyn Places) -> Result<Wants, String> {
        Ok(crate::tools::effects::commit(want))
    }

    fn run(&self, call: &Call, claims: &Claims<'_>, progress: &mut dyn FnMut(&str)) -> Outcome {
        let wanted = crate::tools::effects::commit(call).must;
        let claimed = (wanted.into_iter())
            .map(|want| claims.act(want))
            .next()
            .unwrap_or_else(|| Err("a commit that does nothing".into()));
        let outcome = claimed
            .and_then(|claimed| self.make(&claimed, call))
            .unwrap_or_else(|why| failed(format!("nothing committed: {why}")));
        progress(&outcome.text);
        outcome
    }
}

#[cfg(test)]
mod tests;
