//! `merge` (#1738): unified local ref & child-worktree change tool with
//! `how: "forward" | "merge" | "adopt"`.
mod change;
mod ops;

use super::{
    super::failed,
    git::{BOUND, Git, Program, operator_env},
    plan::{configured, empty},
};
use crate::journal::change::{CellDigest, OpenChange};
use ops::{
    MergeAsked, MergeHow, admit_tip, asked, blocking_files, build_off_ref_merge, commits_in_range,
    hooks_of, parse_child_id, resolve_ref_pair,
};
use std::{ffi::OsString, path::PathBuf, time::Duration};
use writfold_harness::claim::{Claimed, Claims};
use writfold_harness::{
    event::{PlannedCommit, PlannedForward},
    id::AgentId,
    tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool},
    wants::{Places, Wants},
};

/// Test-only hook invoked before writing file `idx` of a proposed change (#1865).
#[cfg(test)]
pub type ChangeFileHook =
    std::sync::Arc<dyn Fn(usize, &std::path::Path) -> Result<(), String> + Send + Sync>;

pub struct Merge {
    pub tree: PathBuf,
    pub trees: crate::trees::Trees,
    pub work: crate::work::Folders,
    pub seen: crate::seen::Seen,
    pub env: Vec<(OsString, OsString)>,
    pub bound: Duration,
    /// Session-scoped store of script-proposed changes (`change:N`, #1865).
    pub proposals: crate::compose::proposal::ProposalStore,
    /// Shared session-local preimage retention store so `/undo` takes back merged proposals (#1865).
    pub undo: crate::tools::edit::undo::UndoStore,
    /// Test-only hook invoked before writing file `idx` of a proposed change
    /// to simulate a stop or mid-change fault cleanly.
    #[cfg(test)]
    pub before_change_file: Option<ChangeFileHook>,
}

impl Merge {
    pub fn new(tree: PathBuf, trees: crate::trees::Trees, seen: crate::seen::Seen) -> Self {
        Self {
            tree,
            trees,
            work: crate::work::Folders::default(),
            seen,
            env: operator_env(),
            bound: BOUND,
            proposals: crate::compose::proposal::ProposalStore::default(),
            undo: crate::tools::edit::undo::UndoStore::default(),
            #[cfg(test)]
            before_change_file: None,
        }
    }

    fn program(&self) -> Program {
        let mut places = super::writable(&self.tree, &self.trees);
        places.extend(self.work.list());
        Program::found(self.env.clone(), &places)
    }

    fn place_of(
        &self,
        agent: AgentId,
        repository: Option<&str>,
    ) -> Result<(PathBuf, Option<PathBuf>), String> {
        if let Some(repo) = repository {
            if let Some(folder) = self.work.named(repo) {
                return Ok((folder.clone(), Some(folder)));
            }
            let tree = self.trees.root(agent, &self.tree)?;
            let canon_tree = std::fs::canonicalize(&tree).unwrap_or(tree.clone());
            let canon_repo = std::fs::canonicalize(repo).map_err(|why| why.to_string())?;
            if canon_repo == canon_tree {
                return Ok((tree, None));
            }
            return Err(format!(
                "{repo} is not the work tree or a work folder of this session"
            ));
        }
        Ok((self.trees.root(agent, &self.tree)?, None))
    }

    /// What the call would merge/forward/adopt, as things are now.
    pub fn planned(&self, agent: AgentId, args: &str) -> Option<PlannedCommit> {
        let asked = asked(args)?;
        Some(self.planned_as(agent, &asked).unwrap_or_else(empty))
    }

    fn planned_as(&self, agent: AgentId, asked: &MergeAsked) -> Result<PlannedCommit, String> {
        if asked.how == MergeHow::Change {
            return change::planned_change(&self.proposals, &asked.from);
        }
        if asked.how == MergeHow::Adopt {
            let _child = parse_child_id(&asked.from)
                .ok_or_else(|| format!("merge adopt: `{}` does not name a child id", asked.from))?;
            return Ok(PlannedCommit {
                folder: None,
                branch: Some(format!("adopt:{}", asked.from)),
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
            });
        }
        let (at, folder) = self.place_of(agent, asked.repository.as_deref())?;
        let program = self.program();
        let mut git = program.at(&at, self.bound);
        let top = git.run(&["rev-parse", "--show-toplevel"])?;
        let top_line = top.line();
        if !top.ok || top_line.is_empty() {
            return Err("the folder is not in a Git repository".to_owned());
        }
        let top = PathBuf::from(top_line);
        let entries = git.silence()?;
        configured(&git, &top, &entries)?;
        let (branch, from_oid, to_oid) = resolve_ref_pair(&mut git, asked)?;
        let commits = commits_in_range(&git, &from_oid, &to_oid);
        let hooks = hooks_of(&git)?;
        let canon = std::fs::canonicalize(&at).unwrap_or(at);
        Ok(PlannedCommit {
            folder: folder.map(|f| f.display().to_string()),
            branch: Some(branch.clone()),
            fresh: None,
            parent: Some(from_oid.clone()),
            places: Vec::new(),
            files: Vec::new(),
            hooks,
            barred: None,
            made: None,
            push: None,
            forward: Some(PlannedForward {
                folder: canon.display().to_string(),
                branch,
                from: from_oid,
                to: to_oid,
                target: asked.from.clone(),
                commits,
            }),
            proposal: None,
        })
    }

    fn make(&self, claimed: &Claimed, call: &Call) -> Result<Outcome, String> {
        let asked = asked(&call.args).ok_or("the arguments are not readable")?;
        if asked.how == MergeHow::Adopt {
            return self.make_adopt(call, &asked);
        }
        let shown = call.commit.as_deref().ok_or("the merge was not planned")?;
        if let Some(why) = &shown.barred {
            return Err(why.clone());
        }
        let fwd = shown.forward.as_ref().ok_or("the merge was not planned")?;
        let (at, _) = self.place_of(call.agent, asked.repository.as_deref())?;
        let program = self.program();
        let mut git = program.at(&at, self.bound);
        git.silence()?;
        let now_head = git.run(&["rev-parse", "-q", "--verify", "HEAD"])?.line();
        admit_tip(&fwd.from, &now_head)?;
        match asked.how {
            MergeHow::Forward => self.make_forward(claimed, call, &git, shown, fwd),
            MergeHow::Merge => self.make_clean_merge(claimed, call, &git, (&asked, shown, fwd)),
            MergeHow::Adopt => self.make_adopt(call, &asked),
            MergeHow::Change => Err("proposed change must be applied via make_change".into()),
        }
    }

    fn make_adopt(&self, call: &Call, asked: &MergeAsked) -> Result<Outcome, String> {
        let child = parse_child_id(&asked.from)
            .ok_or_else(|| format!("merge adopt: `{}` does not name a child id", asked.from))?;
        let into = self.trees.root(call.agent, &self.tree)?;
        let paths = self.trees.take(child, &into)?;
        for path in &paths {
            self.seen.moved(&into.join(path));
        }
        Ok(Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: Status::Ok,
            text: format!(
                "adopted {}: {} path(s) changed in your tree: {}\n",
                asked.from,
                paths.len(),
                paths.join(", ")
            ),
            receipt: Receipt {
                record: None,
                source: None,
                coverage: Coverage::Whole,
                lines: None,
            },
        })
    }

    fn make_forward(
        &self,
        claimed: &Claimed,
        call: &Call,
        git: &Git,
        shown: &PlannedCommit,
        fwd: &PlannedForward,
    ) -> Result<Outcome, String> {
        let blocking = blocking_files(git, &fwd.from, &fwd.to)?;
        if !blocking.is_empty() {
            return Err(format!(
                "changed files stand in the way of fast-forwarding: {}",
                blocking.join(", ")
            ));
        }
        let ref_name = format!("refs/heads/{}", fwd.branch);
        self.advance_ref(claimed, call, git, (&ref_name, &fwd.from, &fwd.to))?;
        let sf: String = fwd.from.chars().take(7).collect();
        let st: String = fwd.to.chars().take(7).collect();
        let count = fwd.commits.len();
        let noun = if count == 1 { "commit" } else { "commits" };
        let mut text = format!(
            "fast-forwarded {} ({sf}..{st} · {count} {noun})",
            fwd.branch
        );
        if !shown.hooks.is_empty() {
            text.push_str(&format!("\nhooks not run: {}", shown.hooks.join(", ")));
        }
        Ok(Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: Status::Ok,
            text,
            receipt: Receipt {
                record: None,
                source: Some(format!("commit:{st}")),
                coverage: Coverage::Whole,
                lines: None,
            },
        })
    }

    fn make_clean_merge(
        &self,
        claimed: &Claimed,
        call: &Call,
        git: &Git,
        (asked, shown, fwd): (&MergeAsked, &PlannedCommit, &PlannedForward),
    ) -> Result<Outcome, String> {
        let msg = asked
            .message
            .clone()
            .unwrap_or_else(|| format!("Merge {} into {}", asked.from, fwd.branch));
        let planned_oid = build_off_ref_merge(claimed, git, (&fwd.from, &fwd.to, &msg))?;
        let blocking = blocking_files(git, &fwd.from, &planned_oid)?;
        if !blocking.is_empty() {
            return Err(format!(
                "changed files stand in the way of merge: {}",
                blocking.join(", ")
            ));
        }
        let ref_name = format!("refs/heads/{}", fwd.branch);
        self.advance_ref(claimed, call, git, (&ref_name, &fwd.from, &planned_oid))?;
        let sn: String = planned_oid.chars().take(7).collect();
        let sf: String = fwd.from.chars().take(7).collect();
        let mut text = format!("merged {} into {} ({sf} -> {sn})", asked.from, fwd.branch);
        if !shown.hooks.is_empty() {
            text.push_str(&format!("\nhooks not run: {}", shown.hooks.join(", ")));
        }
        Ok(Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: Status::Ok,
            text,
            receipt: Receipt {
                record: None,
                source: Some(format!("commit:{sn}")),
                coverage: Coverage::Whole,
                lines: None,
            },
        })
    }

    /// Journal the planned ref OID, update the worktree, then atomically move
    /// the ref via `update-ref --stdin` pinned to `old_tip`.
    fn advance_ref(
        &self,
        claimed: &Claimed,
        call: &Call,
        git: &Git,
        (ref_name, old_tip, new_tip): (&str, &str, &str),
    ) -> Result<(), String> {
        let open = OpenChange {
            call: call.id,
            agent: call.agent,
            cells: vec![CellDigest {
                path: ref_name.to_owned(),
                canonical: format!("ref:{ref_name}"),
                before: Some(old_tip.to_owned()),
                after: Some(new_tip.to_owned()),
                whole: true,
            }],
        };
        self.seen
            .journal_change_open(&open)
            .map_err(|why| format!("change journal failed before moving ref: {why}"))?;
        let now_head = git.run(&["rev-parse", "-q", "--verify", "HEAD"])?.line();
        if let Err(why) = admit_tip(old_tip, &now_head) {
            let _ = self.seen.journal_change_closed(call.id);
            return Err(why);
        }
        let read_tree = git.change(claimed, &["read-tree", "-m", "-u", old_tip, new_tip])?;
        if !read_tree.ok {
            let _ = self.seen.journal_change_closed(call.id);
            return Err(format!("git read-tree failed: {}", read_tree.err));
        }
        let txn = format!("update {ref_name} {new_tip} {old_tip}\n");
        let updated = git.fed(
            claimed,
            &["update-ref", "-m", "writfold merge", "--stdin"],
            &txn,
        )?;
        if !updated.ok {
            let _ = git.change(claimed, &["read-tree", "-m", "-u", new_tip, old_tip]);
            let _ = self.seen.journal_change_closed(call.id);
            return Err(format!(
                "ref {ref_name} moved before update-ref: {}",
                updated.err
            ));
        }
        #[expect(
            clippy::let_underscore_must_use,
            reason = "ref moved cleanly; journal close failure is non-fatal"
        )]
        let _ = self.seen.journal_change_closed(call.id);
        Ok(())
    }
}

impl Tool for Merge {
    fn name(&self) -> &'static str {
        "merge"
    }

    fn kind(&self) -> Kind {
        Kind::Forward
    }

    fn effects(&self, agent: AgentId, want: &Call, places: &dyn Places) -> Result<Wants, String> {
        if let Some(asked) = asked(&want.args)
            && asked.how == MergeHow::Change
        {
            return change::change_effects(&self.proposals, agent, &asked.from, places);
        }
        Ok(crate::tools::effects::commit(want))
    }

    fn run(&self, call: &Call, claims: &Claims<'_>, progress: &mut dyn FnMut(&str)) -> Outcome {
        if let Some(asked) = asked(&call.args)
            && asked.how == MergeHow::Change
        {
            let outcome = self
                .make_change(call, claims, &asked.from)
                .unwrap_or_else(|why| failed(format!("not merged: {why}")));
            progress(&outcome.text);
            return outcome;
        }
        let wanted = crate::tools::effects::commit(call).must;
        let claimed = (wanted.into_iter())
            .map(|want| claims.act(want))
            .next()
            .unwrap_or_else(|| Err("a merge that does nothing".into()));
        let outcome = claimed
            .and_then(|claimed| self.make(&claimed, call))
            .unwrap_or_else(|why| failed(format!("not merged: {why}")));
        progress(&outcome.text);
        outcome
    }
}
