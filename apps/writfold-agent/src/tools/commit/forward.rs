//! `forward` (#1313): fast-forward a branch checked out in the work tree or
//! a work folder to a commit already present locally, made by the host with
//! every hook off (`core.hooksPath=/dev/null`). Asked as `commit` is
//! (`confirm` asks, `auto` once per branch, `flow` held).
use super::{
    super::failed,
    git::{BOUND, Git, Program, operator_env, runnable},
    plan::{configured, empty},
};
use std::{collections::BTreeSet, ffi::OsString, path::PathBuf, time::Duration};
use writfold_harness::claim::{Claimed, Claims};
use writfold_harness::{
    event::{PlannedCommit, PlannedForward},
    id::AgentId,
    tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool},
    wants::{Places, Wants},
};

/// The hooks fast-forwarding a branch would run.
const HOOKS: [&str; 3] = ["post-merge", "post-checkout", "reference-transaction"];

pub struct Forward {
    pub tree: PathBuf,
    pub trees: crate::trees::Trees,
    pub work: crate::work::Folders,
    pub env: Vec<(OsString, OsString)>,
    pub bound: Duration,
}

struct ForwardAsked {
    to: String,
    repository: Option<String>,
}

fn asked(args: &str) -> Option<ForwardAsked> {
    let value: serde_json::Value = serde_json::from_str(args).ok()?;
    let text = |key: &str| {
        value[key]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    Some(ForwardAsked {
        to: text("to")?,
        repository: text("repository"),
    })
}

impl Forward {
    pub fn new(tree: PathBuf, trees: crate::trees::Trees) -> Self {
        Self {
            tree,
            trees,
            work: crate::work::Folders::default(),
            env: operator_env(),
            bound: BOUND,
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
        asked: &ForwardAsked,
    ) -> Result<(PathBuf, Option<PathBuf>), String> {
        if let Some(repo) = &asked.repository {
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

    /// What the call would fast-forward, as things are now.
    pub fn planned(&self, agent: AgentId, args: &str) -> Option<PlannedCommit> {
        let asked = asked(args)?;
        Some(self.planned_as(agent, &asked).unwrap_or_else(empty))
    }

    fn blocking_files(&self, git: &Git, from: &str, to: &str) -> Result<Vec<String>, String> {
        let between = git.run(&[
            "diff-tree",
            "-r",
            "--name-only",
            "--no-commit-id",
            "-z",
            from,
            to,
        ])?;
        if !between.ok {
            return Err(format!("git diff-tree failed: {}", between.err));
        }
        let incoming: BTreeSet<String> = between.fields().into_iter().collect();
        if incoming.is_empty() {
            return Ok(Vec::new());
        }
        let mut dirty = BTreeSet::new();
        for cmd in [
            &[
                "diff",
                "--name-only",
                "-z",
                "--no-renames",
                "--ignore-submodules=all",
            ][..],
            &[
                "diff",
                "--cached",
                "--name-only",
                "-z",
                "--no-renames",
                "--ignore-submodules=all",
            ][..],
            &["ls-files", "-z", "--others", "--exclude-standard"][..],
        ] {
            let said = git.run(cmd)?;
            if said.ok {
                dirty.extend(said.fields());
            }
        }
        Ok(incoming.intersection(&dirty).cloned().collect())
    }

    fn planned_as(&self, agent: AgentId, asked: &ForwardAsked) -> Result<PlannedCommit, String> {
        let (at, folder) = self.place_of(agent, asked)?;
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
        let on = git.run(&["symbolic-ref", "-q", "--short", "HEAD"])?;
        if !on.ok || on.line().is_empty() {
            return Err("HEAD is detached: forward needs a checked-out branch".to_owned());
        }
        let branch = on.line();
        let head = git.run(&["rev-parse", "-q", "--verify", "HEAD"])?;
        if !head.ok {
            return Err("HEAD does not name a commit yet".to_owned());
        }
        let from = head.line();
        let spec = format!("{}^{{commit}}", asked.to);
        let target = git.run(&["rev-parse", "-q", "--verify", "--end-of-options", &spec])?;
        if !target.ok {
            return Err(format!(
                "`{}` is not a commit that is here locally",
                asked.to
            ));
        }
        let to = target.line();
        if from == to {
            return Err(format!("{branch} is already at `{}`", asked.to));
        }
        let ancestor = git.run(&["merge-base", "--is-ancestor", &from, &to])?;
        if !ancestor.ok {
            let short_from: String = from.chars().take(7).collect();
            let short_to: String = to.chars().take(7).collect();
            return Err(format!(
                "{branch} ({short_from}) is not an ancestor of `{}` ({short_to}): not a fast-forward",
                asked.to
            ));
        }
        let blocking = self.blocking_files(&git, &from, &to)?;
        if !blocking.is_empty() {
            return Err(format!(
                "changed files stand in the way of fast-forwarding: {}",
                blocking.join(", ")
            ));
        }
        let commits = commits_in_range(&git, &from, &to);
        let hooks = hooks_of(&git)?;
        let canon = std::fs::canonicalize(&at).unwrap_or(at);
        Ok(PlannedCommit {
            folder: folder.map(|f| f.display().to_string()),
            branch: Some(branch.clone()),
            fresh: None,
            parent: Some(from.clone()),
            places: Vec::new(),
            files: Vec::new(),
            hooks,
            barred: None,
            made: None,
            push: None,
            forward: Some(PlannedForward {
                folder: canon.display().to_string(),
                branch,
                from,
                to,
                target: asked.to.clone(),
                commits,
            }),
            proposal: None,
        })
    }

    fn make(&self, claimed: &Claimed, call: &Call) -> Result<Outcome, String> {
        let asked = asked(&call.args).ok_or("the arguments are not readable")?;
        let shown = call
            .commit
            .as_deref()
            .ok_or("the fast-forward was not planned")?;
        if let Some(why) = &shown.barred {
            return Err(why.clone());
        }
        let fwd = shown
            .forward
            .as_ref()
            .ok_or("the fast-forward was not planned")?;
        let (at, _) = self.place_of(call.agent, &asked)?;
        let program = self.program();
        let mut git = program.at(&at, self.bound);
        let now = self.planned_as(call.agent, &asked)?;
        if now.forward != shown.forward {
            return Err(
                "HEAD, the target, or the work tree changed since this fast-forward was shown; call forward again"
                    .to_owned(),
            );
        }
        git.silence()?;
        let said = git.change(claimed, &["merge", "--ff-only", "-q", &fwd.to])?;
        if !said.ok {
            return Err(format!("git merge --ff-only failed: {}", said.err));
        }
        let head = git.run(&["rev-parse", "HEAD"])?.line();
        let on = git.run(&["symbolic-ref", "-q", "--short", "HEAD"])?.line();
        let exact = head == fwd.to && on == fwd.branch;
        let short_from: String = fwd.from.chars().take(7).collect();
        let short_to: String = fwd.to.chars().take(7).collect();
        let count = fwd.commits.len();
        let noun = if count == 1 { "commit" } else { "commits" };
        let mut text = format!(
            "fast-forwarded {} ({short_from}..{short_to} · {count} {noun})",
            fwd.branch
        );
        if !shown.hooks.is_empty() {
            text.push_str(&format!("\nhooks not run: {}", shown.hooks.join(", ")));
        }
        if !exact {
            text.push_str("\nthe branch is not at the target commit that was shown");
        }
        Ok(Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: Status::Ok,
            text,
            receipt: Receipt {
                record: None,
                source: Some(format!("commit:{short_to}")),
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

impl Tool for Forward {
    fn name(&self) -> &'static str {
        "forward"
    }

    fn kind(&self) -> Kind {
        Kind::Forward
    }

    fn effects(&self, _: AgentId, want: &Call, _: &dyn Places) -> Result<Wants, String> {
        Ok(crate::tools::effects::commit(want))
    }

    fn run(&self, call: &Call, claims: &Claims<'_>, progress: &mut dyn FnMut(&str)) -> Outcome {
        let wanted = crate::tools::effects::commit(call).must;
        let claimed = (wanted.into_iter())
            .map(|want| claims.act(want))
            .next()
            .unwrap_or_else(|| Err("a fast-forward that does nothing".into()));
        let outcome = claimed
            .and_then(|claimed| self.make(&claimed, call))
            .unwrap_or_else(|why| failed(format!("not fast-forwarded: {why}")));
        progress(&outcome.text);
        outcome
    }
}

fn commits_in_range(git: &Git, from: &str, to: &str) -> Vec<(String, String)> {
    let range = format!("{from}..{to}");
    git.run(&["log", "--format=%h\t%s", "-n", "50", &range])
        .ok()
        .filter(|s| s.ok)
        .map(|s| {
            s.line()
                .lines()
                .filter_map(|line| {
                    let (id, subj) = line.split_once('\t')?;
                    Some((id.to_owned(), subj.to_owned()))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn hooks_of(git: &Git) -> Result<Vec<String>, String> {
    let hooks_at = git.hooks_dir()?;
    Ok((HOOKS.iter())
        .filter(|name| runnable(&hooks_at.join(name)))
        .map(|name| (*name).to_owned())
        .chain(git.silenced().map(|name| format!("{name} (configured)")))
        .collect())
}
