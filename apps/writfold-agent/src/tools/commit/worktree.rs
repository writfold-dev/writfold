//! `worktree` (#1294): a new branch and its worktree beside a repository,
//! made by the host as `commit` is. The engine asks the operator for each one
//! over what [`Worktree::planned`] found, and adds the folder as a work
//! folder when this succeeds. The Git commands are tested, not proved.
mod remove;

use super::{
    super::failed,
    git::{BOUND, Git, Program, runnable},
    plan::{configured, empty},
};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::Duration,
};
use writfold_harness::claim::{Claimed, Claims};
use writfold_harness::{
    event::{NewTree, PlannedCommit},
    tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool},
};
use writfold_harness::{
    id::AgentId,
    wants::{Places, Wants},
};
use writfold_runtime::git::host::names_a_program;

/// The hooks adding a worktree would run.
const HOOKS: [&str; 2] = ["post-checkout", "reference-transaction"];

/// The most checkout workers Git is asked for.
const WORKERS: usize = 8;

pub struct Worktree {
    pub tree: PathBuf,
    pub kb: PathBuf,
    /// Where each child works (#526).
    pub trees: crate::trees::Trees,
    /// The work folders (#1293).
    pub work: crate::work::Folders,
    /// Folders shown read-only to the session (#1313): `worktree` may add a
    /// worktree beside a repository in one without making it a work folder.
    pub shown: crate::work::ShownFolders,
    pub roots: crate::roots::Shared,
    /// The operator's environment, which Git is found in.
    pub env: Vec<(OsString, OsString)>,
    /// The longest one Git command may take; the checkout has ten times it.
    pub bound: Duration,
}

/// The arguments of a `worktree` call.
struct NewAsked {
    repository: Option<String>,
    branch: String,
    base: String,
    path: String,
}

fn asked(args: &str) -> Option<NewAsked> {
    let value: serde_json::Value = serde_json::from_str(args).ok()?;
    let text = |key: &str| value[key].as_str().map(str::to_owned);
    Some(NewAsked {
        repository: text("repository").filter(|name| !name.is_empty()),
        branch: text("branch")?,
        base: text("base").unwrap_or_else(|| "HEAD".to_owned()),
        path: text("path")?,
    })
}

/// A repository a worktree may be added to.
struct Repository {
    /// The top of its work tree, canonical.
    top: PathBuf,
    /// The work folder it is, `None` for the agent's tree.
    folder: Option<String>,
}

/// The top of the repository `at` lies in, by name alone.
fn top_of(at: &Path) -> Option<PathBuf> {
    (at.ancestors().find(|dir| dir.join(".git").exists())).map(Path::to_owned)
}

impl Worktree {
    pub fn new(tree: PathBuf, kb: PathBuf, trees: crate::trees::Trees) -> Self {
        Self {
            tree,
            kb,
            trees,
            work: crate::work::Folders::default(),
            shown: crate::work::ShownFolders::default(),
            roots: crate::roots::Shared::default(),
            env: super::git::operator_env(),
            bound: BOUND,
        }
    }

    /// Every place a session writes: no program Git runs may lie in one.
    fn written(&self) -> Vec<PathBuf> {
        let mut places = super::writable(&self.tree, &self.trees);
        places.extend(self.work.list());
        places
    }

    /// The repository `name` means: the agent's tree when none is named,
    /// else a work folder's. Only that of the tree or of a folder itself: a
    /// repository nested below one may have been made by the session, with a
    /// configuration it wrote.
    fn repository(&self, agent: AgentId, name: Option<&str>) -> Result<Repository, String> {
        let tree = self.trees.root(agent, &self.tree)?;
        let tree = std::fs::canonicalize(tree).map_err(|why| why.to_string())?;
        let named = name.map_or_else(|| tree.clone(), |name| tree.join(name));
        let named = std::fs::canonicalize(&named)
            .map_err(|why| format!("the repository {} cannot be read: {why}", named.display()))?;
        let top = top_of(&named).ok_or("the repository is not a Git repository")?;
        if top_of(&tree).as_ref() == Some(&top) {
            return Ok(Repository { top, folder: None });
        }
        let folder =
            (self.work.list().into_iter()).find(|folder| top_of(folder).as_ref() == Some(&top));
        if let Some(folder) = folder {
            return Ok(Repository {
                top,
                folder: Some(folder.display().to_string()),
            });
        }
        // A repository shown read-only to the session may have a worktree
        // added beside it (#1313); the repository itself stays read-only.
        let shown = self.shown.list().into_iter().any(|folder| {
            let folder = std::fs::canonicalize(&folder).unwrap_or(folder);
            top_of(&folder).as_ref() == Some(&top) || top.starts_with(&folder)
        });
        if shown {
            return Ok(Repository { top, folder: None });
        }
        Err(format!(
            "{} is not the repository of the work tree, a work folder, or a shown folder ({})",
            named.display(),
            match agent == AgentId::MAIN {
                true => "/work DIR adds a work folder, or ask to read it first",
                false => "say in your report that you need it: only the operator adds one",
            }
        ))
    }

    /// What the call would make (or remove), as things are now.
    pub fn planned(&self, agent: AgentId, args: &str) -> Option<PlannedCommit> {
        if let Some(rm) = remove::parse_remove(args) {
            return Some(remove::planned(self, agent, &rm));
        }
        let asked = asked(args)?;
        Some(self.planned_as(agent, &asked).unwrap_or_else(empty))
    }

    fn planned_as(&self, agent: AgentId, asked: &NewAsked) -> Result<PlannedCommit, String> {
        let repository = self.repository(agent, asked.repository.as_deref())?;
        let top = &repository.top;
        let written = self.written();
        let program = Program::found(self.env.clone(), &written);
        let mut git = program.at(top, self.bound);
        let entries = git.silence()?;
        configured(&git, top, &entries)?;
        let branch = &asked.branch;
        let formed = git.run(&["check-ref-format", "--branch", branch])?;
        if !formed.ok || formed.line() != *branch || branch.starts_with('-') {
            return Err(format!("`{branch}` is not a branch name Git takes"));
        }
        let held = format!("refs/heads/{branch}");
        if git.run(&["show-ref", "--verify", "-q", &held])?.ok {
            return Err(format!("the branch {branch} exists already"));
        }
        let commit = format!("{}^{{commit}}", asked.base);
        let base = git.run(&["rev-parse", "-q", "--verify", "--end-of-options", &commit])?;
        if !base.ok {
            return Err(format!(
                "the base `{}` is not a commit that is here",
                asked.base
            ));
        }
        let base = super::apart::base(&git, base.line(), &self.trees.snapshots())?;
        let path = beside(top, &asked.path)?;
        from_the_new_folder(&git, &base, &entries)?;
        let hooks_at = git.hooks_dir()?;
        let hooks = (HOOKS.iter())
            .filter(|name| runnable(&hooks_at.join(name)))
            .map(|name| (*name).to_owned())
            .chain(git.silenced().map(|name| format!("{name} (configured)")))
            .collect();
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let roots = self.roots.now();
        let canonical = |path: &Path| std::fs::canonicalize(path).map_err(|why| why.to_string());
        let (tree, kb) = (canonical(&self.tree)?, canonical(&self.kb)?);
        let session = crate::work::Session {
            tree: &tree,
            kb: &kb,
            home: home.as_deref(),
            roots: &roots,
        };
        let place = crate::work::place(&path, session);
        Ok(PlannedCommit {
            folder: repository.folder,
            branch: Some(branch.clone()),
            fresh: None,
            parent: Some(base),
            places: Vec::new(),
            files: Vec::new(),
            hooks,
            barred: None,
            made: Some(NewTree {
                repository: top.display().to_string(),
                path: path.display().to_string(),
                base: asked.base.clone(),
                place,
            }),
            push: None,
            forward: None,
            proposal: None,
        })
    }

    /// Add (or remove) the worktree that was shown; the outcome, or why nothing was.
    fn make(&self, claims: &Claims<'_>, call: &Call) -> Result<Outcome, String> {
        if let Some(rm) = remove::parse_remove(&call.args) {
            return remove::execute(self, claims, call, &rm);
        }
        let shown = call
            .commit
            .as_deref()
            .ok_or("the worktree was not planned")?;
        if let Some(why) = &shown.barred {
            return Err(why.clone());
        }
        let now = self.planned(call.agent, &call.args);
        if now.as_ref() != Some(shown) {
            return Err(now.and_then(|now| now.barred).unwrap_or_else(|| {
                "the repository changed since this worktree was shown; call worktree again"
                    .to_owned()
            }));
        }
        let (Some(made), Some(branch), Some(base)) = (&shown.made, &shown.branch, &shown.parent)
        else {
            return Err("the worktree was not planned".to_owned());
        };
        let program = Program::found(self.env.clone(), &self.written());
        let top = Path::new(&made.repository);
        let mut git = program.at(top, self.bound.saturating_mul(10));
        git.silence()?;
        let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        let workers = cores.min(WORKERS).to_string();
        let folder = Path::new(&made.path);
        let claimed = claims.path(writfold_harness::wants::Act::Write, folder)?;
        let add = [
            "worktree", "add", "-q", "-b", branch, "--", &made.path, base,
        ];
        let said = git.change_with(&claimed, &[("checkout.workers", &workers)], &add)?;
        if !said.ok {
            return Err(format!("git worktree add failed: {}", said.err));
        }
        let mut new = program.at(Path::new(&made.path), self.bound);
        let refreshed = refresh(&claimed, &mut new)?;
        let mut done = self.result(&new, shown, branch, base)?;
        if !refreshed {
            done.text
                .push_str("\nits index was not refreshed: the first git status there does it");
        }
        Ok(done)
    }

    /// Read the new folder back: it is complete only when it is on the new
    /// branch at the base that was shown.
    fn result(
        &self,
        git: &Git,
        shown: &PlannedCommit,
        branch: &str,
        base: &str,
    ) -> Result<Outcome, String> {
        let head = git.run(&["rev-parse", "HEAD"])?.line();
        let on = git.run(&["symbolic-ref", "-q", "--short", "HEAD"])?.line();
        let exact = head == base && on == branch;
        let path = git.at.display();
        let short: String = base.chars().take(7).collect();
        let mut text = format!(
            "{path} · new branch {branch} at {short}\nit is a work folder now: name its files by full paths"
        );
        if !shown.hooks.is_empty() {
            text.push_str(&format!("\nhooks not run: {}", shown.hooks.join(", ")));
        }
        if !exact {
            text.push_str("\nthe worktree is not at the branch and commit that were shown");
        }
        Ok(Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: Status::Ok,
            text,
            receipt: Receipt {
                record: None,
                source: Some(format!("worktree:{branch}")),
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

/// Refresh the new tree's index once, in a later second than the checkout.
/// An index written in the same second as its files holds them as unsure,
/// and every status that may not write it reads them all again (#1368). Only
/// ever in a tree this tool made.
fn refresh(claimed: &Claimed, git: &mut Git) -> Result<bool, String> {
    git.silence()?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let into = now.map_or(0, |now| u64::from(now.subsec_millis()));
    std::thread::sleep(Duration::from_millis(1010_u64.saturating_sub(into)));
    Ok(git
        .change(claimed, &["update-index", "-q", "--refresh"])?
        .ok)
}

/// The new folder `named`: one that does not exist, beside the repository at
/// `top`. A relative path is read from `top`.
fn beside(top: &Path, named: &str) -> Result<PathBuf, String> {
    let at = top.join(named);
    if at.symlink_metadata().is_ok() {
        return Err(format!("the path {named} exists already"));
    }
    let not_beside = || match top.parent() {
        Some(above) => format!(
            "the path {named} is not a new folder beside the repository, in {}",
            above.display()
        ),
        None => "the repository has no folder beside it".to_owned(),
    };
    let parent = at.parent().and_then(|dir| std::fs::canonicalize(dir).ok());
    match (parent, at.file_name()) {
        (Some(parent), Some(name))
            if Some(parent.as_path()) == top.parent() && !named.chars().any(char::is_control) =>
        {
            Ok(parent.join(name))
        }
        _ => Err(not_beside()),
    }
}

/// Refuse a configured program named by a path relative to the work tree: in
/// the new folder it would be the file the base holds, which a session may
/// have committed.
fn from_the_new_folder(git: &Git, base: &str, fields: &[String]) -> Result<(), String> {
    for entry in fields.iter().skip(1).step_by(2) {
        let Some((key, value)) = entry.split_once('\n') else {
            continue;
        };
        if !names_a_program(key) {
            continue;
        }
        let words = value.split(|c: char| c.is_whitespace() || "\"'=;|&()<>".contains(c));
        for word in words.filter(|word| word.contains('/') && !word.starts_with('/')) {
            let held = format!("{base}:{}", word.trim_start_matches("./"));
            if word.starts_with('.') || git.run(&["cat-file", "-e", &held])?.ok {
                return Err(format!(
                    "`{key}` runs `{word}`, a file the new folder would take from the base"
                ));
            }
        }
    }
    Ok(())
}

impl Tool for Worktree {
    fn name(&self) -> &'static str {
        "worktree"
    }

    fn kind(&self) -> Kind {
        Kind::Worktree
    }

    fn effects(&self, agent: AgentId, call: &Call, places: &dyn Places) -> Result<Wants, String> {
        Ok(crate::tools::effects::worktree(agent, call, places))
    }

    fn run(&self, call: &Call, claims: &Claims<'_>, progress: &mut dyn FnMut(&str)) -> Outcome {
        let outcome = self
            .make(claims, call)
            .unwrap_or_else(|why| failed(format!("no worktree made: {why}")));
        progress(&outcome.text);
        outcome
    }
}

#[cfg(test)]
mod tests;
