//! A child's own tree (#526): a Git worktree under the repository's
//! private directory (`<git-dir>/writfold/child-trees/`), never in the operator's
//! checkout, made when the engine says a child asked for `tree: own`,
//! sealed as one commit when the child's turn ends, applied to the parent's
//! tree by `adopt`, and removed after adoption or with the session.
//! Which child may be adopted by whom is the proved `native::fleet::taking`
//! and whether its commit applies is `native::fleet::adopt`; creating and
//! removing the worktree and the Git plumbing are tested, not proved.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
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
    /// The commit could not be made.
    failed: bool,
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
    /// Held while this session has trees.
    lock: Option<std::fs::File>,
    /// What the operator is to be told, not yet taken, and the trees it
    /// names.
    notices: Vec<(String, Vec<PathBuf>)>,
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
        let under = git_dir.join(left::UNDER);
        let (new, all) = left::behind(git_dir);
        if let Some(line) = said::left_behind(&new, all, &under) {
            let shown = new.into_iter().take(left::MOST).collect();
            trees.lock().notices.push((line, shown));
        }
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

    /// What the operator is to be told, once. A tree counts as named only
    /// from here, where its line is shown.
    pub fn take_notices(&self) -> Vec<String> {
        let notices = std::mem::take(&mut self.lock().notices);
        let shown = notices.into_iter().map(|(line, trees)| {
            left::named(&trees);
            line
        });
        shown.collect()
    }

    /// Hold this session's lock, where it is not held yet.
    fn hold(&self) {
        let mut inner = self.lock();
        let Some((_, git_dir, session)) = &inner.home else {
            return;
        };
        let (under, session) = (git_dir.join(left::UNDER), session.clone());
        // A command that looks at the trees holds a lock for a moment.
        for _ in 0..left::TRIES {
            if inner.lock.is_some() {
                return;
            }
            inner.lock = left::lock(&under, &session);
            if inner.lock.is_none() {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
    }

    /// The folder the children's trees are made in.
    pub fn kept_under(&self) -> Option<PathBuf> {
        let home = self.lock().home.clone();
        home.map(|(_, git_dir, _)| git_dir.join(left::UNDER))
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
        // An agent's folder is made once and never moves: a session yes to
        // a run names the agent for its folder (#1351).
        if self.lock().kids.contains_key(&agent) {
            return Grown::default();
        }
        let path = git_dir
            .join(left::UNDER)
            .join(format!("{session}-{number}"));
        self.hold();
        // What is noted beside a tree that is there stays.
        if std::fs::symlink_metadata(&path).is_err() {
            left::unmarked(&path);
        }
        let made = (|| {
            let (base, head, left_out) = snapshot(&main)?;
            std::fs::create_dir_all(path.parent().ok_or("no parent")?)
                .map_err(|why| why.to_string())?;
            let at = path.display().to_string();
            write(&main, &["worktree", "add", "--detach", &at, &base])?;
            left::record(&path, &base, &head);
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
        self.hold();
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
                failed: false,
            })
        })();
        let line = match &sealed {
            Ok(Sealed {
                commit: Some(commit),
                paths,
                ..
            }) => format!(
                "# tree=own base={} commit={} changed={}: {}",
                short(&base),
                short(commit),
                paths.len(),
                left::capped(paths)
            ),
            Ok(_) => format!("# tree=own base={} commit=none changed=0", short(&base)),
            Err(why) => format!(
                "# tree=own base={} commit=failed: {}",
                short(&base),
                said::git_said(why)
            ),
        };
        let ignored = ignored(&path);
        let moved = matches!(&sealed, Ok(Sealed { commit: None, .. }))
            .then(|| ending::moved(&path, &base))
            .flatten();
        let keep = sealed.is_err() || !still.is_empty() || moved.is_some();
        let committed = matches!(
            &sealed,
            Ok(Sealed {
                commit: Some(_),
                ..
            })
        );
        let line = match moved {
            Some(moved) => format!("{line}\n# {}", said::moved(&moved)),
            None => line,
        };
        let tree = (keep, committed, path.as_path());
        let line = said::sealed(line, &snapshot_left, (&still, &ignored), tree);
        if let Some(kid) = self.lock().kids.get_mut(&agent) {
            kid.keep = keep;
            kid.sealed = Some(sealed.unwrap_or_else(|_| Sealed {
                failed: true,
                ..Sealed::default()
            }));
        }
        line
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
        ending::remove(&main, &path);
    }
}

/// What a child wrote that the repository's rules ignore, a folder that is
/// all ignored as one.
fn ignored(tree: &Path) -> Vec<String> {
    let args = [
        "ls-files",
        "--others",
        "--ignored",
        "--exclude-standard",
        "--directory",
        "--no-empty-directory",
        "-z",
    ];
    let listed = read(tree, &args).unwrap_or_default();
    (listed.split('\0'))
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect()
}

mod adopt;
pub(crate) mod cli;
mod ending;
pub(crate) mod left;
mod said;
mod snapshot;
pub use snapshot::{EARLIER, SUBJECT, Snapshot};
#[cfg(test)]
mod tests;
