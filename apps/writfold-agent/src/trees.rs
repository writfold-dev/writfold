//! A child's own tree (#526): a Git worktree under the repository's
//! private directory (`<git-dir>/writfold/trees/`), never in the operator's
//! checkout, made when the engine says a child asked for `tree: own`,
//! sealed as one commit when the child's turn ends, applied to the parent's
//! tree by `adopt`, and removed after adoption or with the session.
//! Which child may be adopted by whom is the proved `native::fleet::taking`
//! and whether its commit applies is `native::fleet::adopt`; creating and
//! removing the worktree and the Git plumbing are tested, not proved.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use writfold_core::native::fleet::{self, Adopt};
use writfold_harness::id::AgentId;

/// What a child's tree came to when its turn ended.
#[derive(Clone, Debug, Default)]
struct Sealed {
    /// The commit of what it wrote, none when it changed nothing.
    commit: Option<String>,
    /// The paths that commit changes.
    paths: Vec<String>,
}

#[derive(Debug)]
struct Kid {
    path: PathBuf,
    base: String,
    sealed: Option<Sealed>,
    /// Why the tree could not be made: every call of the child refuses.
    problem: Option<String>,
}

#[derive(Debug, Default)]
struct Inner {
    /// The session's tree, and the repository's private directory.
    home: Option<(PathBuf, PathBuf, String)>,
    kids: BTreeMap<AgentId, Kid>,
    adopted: BTreeSet<AgentId>,
}

/// The trees of a session's children, shared by the tools and the driver.
#[derive(Clone, Debug, Default)]
pub struct Trees(Arc<Mutex<Inner>>);

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .map_err(|why| format!("git: {why}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_owned())
    } else {
        let said = String::from_utf8_lossy(&out.stderr);
        Err(format!("git {}: {}", args.join(" "), said.trim()))
    }
}

fn short(sha: &str) -> &str {
    sha.get(..12).unwrap_or(sha)
}

impl Trees {
    /// Trees of the session `session`, made from `main`, kept under
    /// `git_dir`.
    pub fn new(main: &Path, git_dir: &Path, session: &str) -> Self {
        let clean: String = (session.chars())
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let trees = Self::default();
        trees.lock().home = Some((main.to_path_buf(), git_dir.to_path_buf(), clean));
        trees
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Whether this session can make trees at all.
    pub fn can(&self) -> bool {
        self.lock().home.is_some()
    }

    /// Where `agent` works: its own tree, or `main`. A tree that could not
    /// be made is the reason.
    pub fn root(&self, agent: AgentId, main: &Path) -> Result<PathBuf, String> {
        match self.lock().kids.get(&agent) {
            Some(Kid {
                problem: Some(why), ..
            }) => Err(why.clone()),
            Some(kid) => Ok(kid.path.clone()),
            None => Ok(main.to_path_buf()),
        }
    }

    /// Where the KB is for `agent`: a KB inside the session's tree is the
    /// same place inside the agent's own tree, so a child's tree is not
    /// taken for the KB it lies in.
    pub fn kb_for(&self, agent: AgentId, main: &Path, kb: &Path) -> PathBuf {
        let own = self.lock().kids.get(&agent).map(|kid| kid.path.clone());
        match (own, kb.strip_prefix(main)) {
            (Some(root), Ok(rest)) => root.join(rest),
            _ => kb.to_path_buf(),
        }
    }

    /// Make tree `number` for `agent`: a detached worktree at the session
    /// tree's present commit.
    pub fn grow(&self, agent: AgentId, number: u64) {
        let Some((main, git_dir, session)) = self.lock().home.clone() else {
            return;
        };
        let path = git_dir
            .join("writfold/trees")
            .join(format!("{session}-{number}"));
        let made = (|| {
            let base = git(&main, &["rev-parse", "HEAD"])?;
            std::fs::create_dir_all(path.parent().ok_or("no parent")?)
                .map_err(|why| why.to_string())?;
            let at = path.display().to_string();
            git(&main, &["worktree", "add", "--detach", &at, &base])?;
            Ok::<String, String>(base)
        })();
        let kid = match made {
            Ok(base) => Kid {
                path,
                base,
                sealed: None,
                problem: None,
            },
            Err(why) => Kid {
                path,
                base: String::new(),
                sealed: None,
                problem: Some(format!(
                    "this agent's tree of its own could not be made: {why}"
                )),
            },
        };
        self.lock().kids.insert(agent, kid);
    }

    /// Seal what `agent` wrote in its tree as one commit, and say what it
    /// came to for its report.
    pub fn seal(&self, agent: AgentId) -> String {
        let (path, base) = match self.lock().kids.get(&agent) {
            Some(kid) if kid.problem.is_none() => (kid.path.clone(), kid.base.clone()),
            _ => return String::new(),
        };
        let sealed = (|| {
            git(&path, &["add", "-A"])?;
            if git(&path, &["diff", "--cached", "--quiet"]).is_ok() {
                return Ok::<Sealed, String>(Sealed::default());
            }
            let message = format!("writfold: the work of agent {}", agent.0);
            let identity = [
                "-c",
                "user.name=writfold",
                "-c",
                "user.email=writfold@localhost",
            ];
            let mut commit = vec!["commit", "-q", "--no-verify", "-m", &message];
            commit.splice(0..0, identity);
            git(&path, &commit)?;
            let at = git(&path, &["rev-parse", "HEAD"])?;
            let paths = git(&path, &["diff", "--name-only", &base, &at])?;
            Ok(Sealed {
                commit: Some(at),
                paths: paths.lines().map(str::to_owned).collect(),
            })
        })();
        let line = match &sealed {
            Ok(Sealed {
                commit: Some(commit),
                paths,
            }) => format!(
                "# tree=own base={} commit={} changed={}: {}",
                short(&base),
                short(commit),
                paths.len(),
                paths.join(", ")
            ),
            Ok(_) => format!("# tree=own base={} commit=none changed=0", short(&base)),
            Err(why) => format!("# tree=own base={} commit=failed: {why}", short(&base)),
        };
        if let Some(kid) = self.lock().kids.get_mut(&agent) {
            kid.sealed = Some(sealed.unwrap_or_default());
        }
        line
    }

    /// Apply `agent`'s sealed commit to `main`, once, onto a base that is
    /// still an ancestor with no touched path changed since. The paths it
    /// changed, or why nothing was changed.
    pub fn take(&self, agent: AgentId, main: &Path) -> Result<Vec<String>, String> {
        let (base, sealed, path, done) = {
            let inner = self.lock();
            let kid = inner.kids.get(&agent).ok_or("it has no tree of its own")?;
            let sealed = kid.sealed.clone().ok_or("its tree is not sealed")?;
            (
                kid.base.clone(),
                sealed,
                kid.path.clone(),
                inner.adopted.contains(&agent),
            )
        };
        let Some(commit) = sealed.commit else {
            return Err("it changed no file: there is nothing to adopt".into());
        };
        let ancestor = git(main, &["merge-base", "--is-ancestor", &base, "HEAD"]).is_ok();
        let clean = ancestor && self.unchanged_since(main, &base, &sealed.paths);
        match fleet::adopt(done, ancestor, clean) {
            Adopt::Apply => {}
            Adopt::Again => return Err("it was adopted already".into()),
            Adopt::BaseMoved => {
                return Err(format!(
                    "its base {} is not an ancestor of your tree now; nothing was changed",
                    short(&base)
                ));
            }
            Adopt::Conflict => {
                return Err(
                    "a path it changed was changed in your tree since its base; nothing was changed; resolve it yourself, the harness never merges"
                        .into(),
                );
            }
        }
        let patch = Command::new("git")
            .arg("-C")
            .arg(&path)
            .args(["diff", "--binary", &base, &commit])
            .output()
            .map_err(|why| why.to_string())?;
        let mut apply = Command::new("git")
            .arg("-C")
            .arg(main)
            .args(["apply", "--whitespace=nowarn"])
            .stdin(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|why| why.to_string())?;
        if let Some(mut stdin) = apply.stdin.take() {
            use std::io::Write;
            stdin
                .write_all(&patch.stdout)
                .map_err(|why| why.to_string())?;
        }
        let done = apply.wait_with_output().map_err(|why| why.to_string())?;
        if !done.status.success() {
            return Err(format!(
                "the patch did not apply; nothing was changed: {}",
                String::from_utf8_lossy(&done.stderr).trim()
            ));
        }
        self.lock().adopted.insert(agent);
        self.forget(agent);
        Ok(sealed.paths)
    }

    /// Whether no path of `paths` differs from `base` in `main`'s work tree
    /// (a file the base lacked must not exist there either).
    fn unchanged_since(&self, main: &Path, base: &str, paths: &[String]) -> bool {
        paths.iter().all(|path| {
            let at_base = git(main, &["cat-file", "-e", &format!("{base}:{path}")]).is_ok();
            if at_base {
                git(main, &["diff", "--quiet", base, "--", path]).is_ok()
            } else {
                !main.join(path).exists()
            }
        })
    }

    /// Remove `agent`'s worktree, if it has one.
    fn forget(&self, agent: AgentId) {
        let (main, path) = {
            let inner = self.lock();
            match (inner.home.as_ref(), inner.kids.get(&agent)) {
                (Some((main, ..)), Some(kid)) => (main.clone(), kid.path.clone()),
                _ => return,
            }
        };
        let at = path.display().to_string();
        let removed = git(&main, &["worktree", "remove", "--force", &at]);
        if removed.is_err() {
            std::fs::remove_dir_all(&path).unwrap_or_default();
            git(&main, &["worktree", "prune"]).unwrap_or_default();
        }
    }
}

impl Drop for Inner {
    /// The session ends: every tree that is left goes.
    fn drop(&mut self) {
        let Some((main, ..)) = self.home.clone() else {
            return;
        };
        for kid in self.kids.values() {
            if kid.path.exists() {
                let at = kid.path.display().to_string();
                if git(&main, &["worktree", "remove", "--force", &at]).is_err() {
                    std::fs::remove_dir_all(&kid.path).unwrap_or_default();
                }
            }
        }
        git(&main, &["worktree", "prune"]).unwrap_or_default();
    }
}

#[cfg(test)]
mod tests;
