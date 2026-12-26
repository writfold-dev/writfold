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
use std::sync::{Arc, Mutex};
use writfold_core::native::fleet::{self, Adopt};
use writfold_harness::id::AgentId;
use writfold_harness::port::Grown;
use writfold_runtime::git::start::{self, Does, GitCommand};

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
    /// What the tree started from: a snapshot of the parent's tree, or its
    /// HEAD when nothing was uncommitted.
    base: String,
    /// The commit the parent's tree was on when the snapshot was taken.
    head: String,
    sealed: Option<Sealed>,
    /// What the snapshot did not record.
    left_out: Vec<String>,
    /// The tree holds files that are in no commit of it: it stays.
    keep: bool,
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

/// `args`, the first of them the subcommand, in a tree of the session's.
/// Commits are Writfold's own and unsigned; code keeps its filters.
fn git_at(dir: &Path, args: &[&str], writes: bool) -> Result<GitCommand, String> {
    let (subcommand, rest) = args.split_first().ok_or("no Git command")?;
    let does = match writes {
        true => Does::Writes(crate::filters::programs()),
        false => Does::reading(subcommand, rest, crate::filters::programs()),
    };
    let mut git = start::operator(dir, does, subcommand)?;
    git.setting("commit.gpgsign", "false")
        .setting("user.name", "writfold")
        .setting("user.email", "writfold@localhost")
        .args(rest);
    Ok(git)
}

fn said(mut git: GitCommand, args: &[&str]) -> Result<String, String> {
    let out = git.output().map_err(|why| why.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_owned())
    } else {
        let said = String::from_utf8_lossy(&out.stderr);
        Err(format!("git {}: {}", args.join(" "), said.trim()))
    }
}

/// A command that only reads.
fn read(dir: &Path, args: &[&str]) -> Result<String, String> {
    said(git_at(dir, args, false)?, args)
}

/// A command that writes: the index, an object, a ref or a tree.
fn write(dir: &Path, args: &[&str]) -> Result<String, String> {
    said(git_at(dir, args, true)?, args)
}

/// A commit of the work tree as it is now (tracked changes and untracked,
/// non-ignored files) on top of HEAD, made in a temporary index so neither
/// the index nor HEAD moves; the commit is HEAD itself when nothing differs.
/// The snapshot, the HEAD it was taken on and the submodules it left out.
fn snapshot(main: &Path) -> Result<(String, String, Vec<String>), String> {
    let head = read(main, &["rev-parse", "HEAD"])?;
    let real = read(
        main,
        &["rev-parse", "--path-format=absolute", "--git-path", "index"],
    )?;
    static MADE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nth = MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    // A name nothing else can have put there first.
    let salt = std::hash::BuildHasher::hash_one(&std::hash::RandomState::new(), nth);
    let temp = std::env::temp_dir().join(format!(
        "writfold-snapshot-{}-{salt:016x}.index",
        std::process::id()
    ));
    let temp_name = temp.display().to_string();
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a leftover temporary file does not change what is reported"
    )]
    let _ = std::fs::remove_file(&temp);
    let made = (|| {
        if std::fs::copy(&real, &temp).is_err() {
            indexed(main, &temp_name, &["read-tree", "HEAD"])?;
        }
        let left_out = add_all(main, Some(&temp_name))?;
        let tree = indexed(main, &temp_name, &["write-tree"])?;
        if tree == read(main, &["rev-parse", "HEAD^{tree}"])? {
            return Ok::<_, String>((head.clone(), left_out));
        }
        let made = write(
            main,
            &[
                "commit-tree",
                &tree,
                "-p",
                &head,
                "-m",
                snapshot::SUBJECT,
                "-m",
                snapshot::BODY,
            ],
        )?;
        Ok((made, left_out))
    })();
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a leftover temporary file does not change what is reported"
    )]
    let _ = std::fs::remove_file(&temp);
    let (base, left_out) = made?;
    Ok((base, head, left_out))
}

/// `git add -A` in `dir`, into `index` when one is named. The submodules it
/// did not record come back.
fn add_all(dir: &Path, index: Option<&str>) -> Result<Vec<String>, String> {
    let args = ["add", "-A"];
    let mut git = git_at(dir, &args, true)?;
    if let Some(index) = index {
        git.env("GIT_INDEX_FILE", index);
    }
    let out = git.output().map_err(|why| why.to_string())?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr);
        return Err(format!("git add -A: {}", said.trim()));
    }
    Ok(git.left_out().to_vec())
}

/// `git` with a temporary index in place of the real one.
fn indexed(dir: &Path, index: &str, args: &[&str]) -> Result<String, String> {
    let mut git = git_at(dir, args, true)?;
    git.env("GIT_INDEX_FILE", index);
    said(git, args)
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

    /// Trees of the session `session` of the work tree `main` is in, kept
    /// under the private directory its repository's work trees share; none
    /// where it is in no repository.
    pub fn of(main: &Path, session: &str) -> Self {
        let asked = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
        read(main, &asked)
            .map(|git_dir| Self::new(main, Path::new(&git_dir), session))
            .unwrap_or_default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The folder the children's trees are made in.
    pub fn kept_under(&self) -> Option<PathBuf> {
        let home = self.lock().home.clone();
        home.map(|(_, git_dir, _)| git_dir.join("writfold/trees"))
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
    pub fn grow(&self, agent: AgentId, number: u64) -> Grown {
        let Some((main, git_dir, session)) = self.lock().home.clone() else {
            return Grown::default();
        };
        let path = git_dir
            .join("writfold/trees")
            .join(format!("{session}-{number}"));
        let made = (|| {
            let (base, head, left_out) = snapshot(&main)?;
            std::fs::create_dir_all(path.parent().ok_or("no parent")?)
                .map_err(|why| why.to_string())?;
            let at = path.display().to_string();
            write(&main, &["worktree", "add", "--detach", &at, &base])?;
            Ok::<_, String>((base, head, left_out))
        })();
        let kid = match made {
            Ok((base, head, left_out)) => Kid {
                path,
                base,
                head,
                left_out,
                keep: false,
                sealed: None,
                problem: None,
            },
            Err(why) => Kid {
                path,
                base: String::new(),
                head: String::new(),
                left_out: Vec::new(),
                keep: false,
                sealed: None,
                problem: Some(format!(
                    "this agent's tree of its own could not be made: {why}"
                )),
            },
        };
        let made = kid.problem.is_none();
        let left_out = said::not_in_the_snapshot(&kid.left_out);
        self.lock().kids.insert(agent, kid);
        Grown {
            child: made.then(|| match &left_out {
                Some(line) => format!("{}\n{line}", snapshot::NOTE),
                None => snapshot::NOTE.to_owned(),
            }),
            operator: left_out,
        }
    }

    /// Seal what `agent` wrote in its tree as one commit, and say what it
    /// came to for its report.
    pub fn seal(&self, agent: AgentId) -> String {
        let (path, base, snapshot_left) = match self.lock().kids.get(&agent) {
            Some(kid) if kid.problem.is_none() => {
                (kid.path.clone(), kid.base.clone(), kid.left_out.clone())
            }
            _ => return String::new(),
        };
        let mut still = Vec::new();
        let sealed = (|| {
            // A branch of the child's holds what was approved for it and
            // nothing more: what is sealed goes on a detached HEAD.
            if read(&path, &["symbolic-ref", "-q", "HEAD"]).is_ok() {
                write(&path, &["switch", "-q", "--detach"])?;
            }
            still = add_all(&path, None)?;
            let changed = read(&path, &["diff", "--cached", "--quiet"]).is_err();
            if changed {
                let message = format!("writfold: the work of agent {}", agent.0);
                write(&path, &["commit", "-q", "--no-verify", "-m", &message])?;
            }
            // What the child committed itself is its work too.
            let at = read(&path, &["rev-parse", "HEAD"])?;
            let own = read(&path, &["merge-base", "--is-ancestor", &base, &at]).is_ok();
            if !changed && (at == base || !own) {
                return Ok::<Sealed, String>(Sealed::default());
            }
            let paths = read(&path, &["diff", "--name-only", &base, &at])?;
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
        let line = said::sealed(line, &snapshot_left, &still, &path);
        if let Some(kid) = self.lock().kids.get_mut(&agent) {
            kid.keep = !still.is_empty();
            kid.sealed = Some(sealed.unwrap_or_default());
        }
        line
    }

    /// Apply `agent`'s sealed commit to `main`, once, onto a base that is
    /// still an ancestor with no touched path changed since. The paths it
    /// changed, or why nothing was changed.
    pub fn take(&self, agent: AgentId, main: &Path) -> Result<Vec<String>, String> {
        let (base, head, sealed, path, done) = {
            let inner = self.lock();
            let kid = inner.kids.get(&agent).ok_or("it has no tree of its own")?;
            let sealed = kid.sealed.clone().ok_or("its tree is not sealed")?;
            (
                kid.base.clone(),
                kid.head.clone(),
                sealed,
                kid.path.clone(),
                inner.adopted.contains(&agent),
            )
        };
        let Some(commit) = sealed.commit else {
            return Err("it changed no file: there is nothing to adopt".into());
        };
        let ancestor = read(main, &["merge-base", "--is-ancestor", &head, "HEAD"]).is_ok();
        let clean = ancestor && self.unchanged_since(main, &base, &sealed.paths);
        match fleet::adopt(done, ancestor, clean) {
            Adopt::Apply => {}
            Adopt::Again => return Err("it was adopted already".into()),
            Adopt::BaseMoved => {
                return Err(format!(
                    "the commit your tree was on when it began ({}) is not an ancestor of your tree now; nothing was changed",
                    short(&head)
                ));
            }
            Adopt::Conflict => {
                return Err(
                    "a path it changed was changed in your tree since it began; nothing was changed; resolve it yourself, the harness never merges"
                        .into(),
                );
            }
        }
        let patch = git_at(&path, &["diff", "--binary", &base, &commit], false)?
            .output()
            .map_err(|why| why.to_string())?;
        let mut apply = git_at(main, &["apply", "--whitespace=nowarn"], true)?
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

    /// Whether no path of `paths` differs from `base` in `main`'s work
    /// tree as it is now, uncommitted changes and untracked files included
    /// (a file the base lacked must not exist there either).
    fn unchanged_since(&self, main: &Path, base: &str, paths: &[String]) -> bool {
        paths.iter().all(|path| {
            let there = main.join(path);
            match read(main, &["rev-parse", &format!("{base}:{path}")]) {
                Ok(blob) => {
                    there.is_file()
                        && read(main, &["hash-object", "--", path]).is_ok_and(|now| now == blob)
                }
                Err(_) => !there.exists(),
            }
        })
    }

    /// Remove `agent`'s worktree, if it has one.
    fn forget(&self, agent: AgentId) {
        let (main, path) = {
            let inner = self.lock();
            match (inner.home.as_ref(), inner.kids.get(&agent)) {
                (Some((main, ..)), Some(kid)) if !kid.keep => (main.clone(), kid.path.clone()),
                _ => return,
            }
        };
        remove(&main, &path);
    }
}

/// Remove the tree at `path`, a worktree this session added to `main`, with
/// its entry and no other: the person's work trees are theirs, on a disk
/// that is away too.
fn remove(main: &Path, path: &Path) {
    let at = path.display().to_string();
    let args = ["worktree", "remove", "--force", &at];
    if write(main, &args).is_err() {
        std::fs::remove_dir_all(path).unwrap_or_default();
        // With its folder gone Git takes the entry.
        write(main, &args).unwrap_or_default();
    }
}

impl Drop for Inner {
    /// The session ends: every tree that is left goes.
    fn drop(&mut self) {
        let Some((main, ..)) = self.home.clone() else {
            return;
        };
        for (agent, kid) in &self.kids {
            // An adopted one went as it was taken.
            if kid.problem.is_none() && !kid.keep && !self.adopted.contains(agent) {
                remove(&main, &kid.path);
            }
        }
    }
}

mod said;
mod snapshot;
pub use snapshot::{EARLIER, SUBJECT, Snapshot};
#[cfg(test)]
mod tests;
