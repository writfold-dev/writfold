//! What becomes of the children's trees as the session ends. A tree whose
//! commit nobody took stays: its own HEAD keeps the commit from Git's
//! collection, and no push or fetch carries it.
use super::{Inner, Kid, left, read, said, short, write};
use std::path::{Path, PathBuf};
use writfold_harness::id::AgentId;

/// Whether the tree at `path` holds nothing but `base`: no change, no
/// untracked or ignored file, nothing in a submodule's folder. Where that
/// cannot be found out, it does.
pub(super) fn untouched(path: &Path, base: &str) -> bool {
    let at_base = read(path, &["rev-parse", "HEAD"]).is_ok_and(|head| head == base);
    at_base && clean(path)
}

/// Whether the tree at `path` holds nothing its HEAD does not.
pub(super) fn clean(path: &Path) -> bool {
    status(path).is_ok_and(|said| said.is_empty()) && submodules_empty(path)
}

/// What the status of the tree at `path` lists, ignored files too.
pub(super) fn status(path: &Path) -> Result<String, String> {
    let args = [
        "status",
        "--porcelain",
        "--ignored",
        "--untracked-files=all",
    ];
    read(path, &args)
}

/// Whether nothing stands in the folder of a submodule, which a status does
/// not show.
pub(super) fn submodules_empty(path: &Path) -> bool {
    let empty = |entry: &str| {
        let name = entry.split_once('\t').map_or("", |(_, name)| name);
        std::fs::read_dir(path.join(name)).map_or(true, |mut held| held.next().is_none())
    };
    read(path, &["ls-files", "-s", "-z"]).is_ok_and(|listed| {
        (listed.split('\0'))
            .filter(|entry| entry.starts_with("160000 "))
            .all(empty)
    })
}

/// Remove the tree at `path` of the work tree `main`, and what is kept
/// beside it.
pub(super) fn remove(main: &Path, path: &Path) {
    let at = path.display().to_string();
    let args = ["worktree", "remove", "--force", &at];
    if write(main, &args).is_err() {
        std::fs::remove_dir_all(path).unwrap_or_default();
        // With its folder gone this takes its entry and no other: the
        // person's work trees are theirs, away or not.
        write(main, &args).unwrap_or_default();
    }
    left::unmarked(path);
}

/// What the HEAD of the tree at `path` is, where it is not `base` and the
/// tree sealed no commit; a HEAD that cannot be read is not known to be it.
pub(super) fn moved(path: &Path, base: &str) -> Option<Moved> {
    let head = read(path, &["rev-parse", "HEAD"]).ok();
    if head.as_deref() == Some(base) {
        return None;
    }
    let held = head.as_deref().is_some_and(|head| in_a_ref(path, head));
    Some(Moved { head, held })
}

/// A HEAD that left the commit its tree began from.
pub(super) struct Moved {
    pub head: Option<String>,
    /// A branch, tag or other ref holds it.
    pub held: bool,
}

/// Whether some ref that outlasts the tree at `path` holds `commit`: none
/// under `refs/writfold`, and none of the tree's own. Where that cannot be
/// told, none does.
pub(super) fn in_a_ref(path: &Path, commit: &str) -> bool {
    let args = ["for-each-ref", "--format=%(refname)", "--contains", commit];
    let gone = [
        "refs/writfold/",
        "refs/worktree/",
        "refs/bisect/",
        "refs/rewritten/",
    ];
    read(path, &args)
        .is_ok_and(|refs| (refs.lines()).any(|name| !gone.iter().any(|at| name.starts_with(at))))
}

/// What `git cherry-pick -n` takes to bring over `commit` of the tree at
/// `path`, which began at `base`.
pub(super) fn picked(path: &Path, base: &str, commit: &str) -> String {
    let parent = read(path, &["rev-parse", &format!("{commit}^")]);
    match parent.is_ok_and(|parent| parent == base) {
        true => short(commit).to_owned(),
        false => format!("{}..{}", short(base), short(commit)),
    }
}

impl Inner {
    /// The commit of `kid`'s that nobody took.
    fn untaken<'a>(&self, agent: AgentId, kid: &'a Kid) -> Option<&'a str> {
        let commit = kid.sealed.as_ref().and_then(|s| s.commit.as_deref());
        commit.filter(|_| !self.adopted.contains(&agent))
    }

    /// Say, for the program to print as it leaves, what this session keeps.
    fn say_kept(&self, running: &[(AgentId, &Path)]) {
        for (agent, path) in running {
            left::say_at_exit(said::still_running(*agent, path), vec![path.to_path_buf()]);
        }
        let there = |kid: &&Kid| kid.problem.is_none() && kid.path.exists();
        let failed: Vec<PathBuf> = (self.kids.values().filter(there))
            .filter(|kid| kid.keep && kid.sealed.is_some())
            .map(|kid| kid.path.clone())
            .collect();
        if let Some(line) = said::kept(&failed) {
            let shown = failed.into_iter().take(left::MOST).collect();
            left::say_at_exit(line, shown);
        }
        let untaken = self.kids.iter().filter(|(_, kid)| there(kid));
        let untaken =
            untaken.filter_map(|(agent, kid)| Some((*agent, kid, self.untaken(*agent, kid)?)));
        for (agent, kid, commit) in untaken.take(left::MOST) {
            let pick = picked(&kid.path, &kid.base, commit);
            let line = said::not_adopted(agent, &kid.path, &pick);
            left::say_at_exit(line, vec![kid.path.clone()]);
        }
        let Some((_, git_dir, _)) = &self.home else {
            return;
        };
        if self.kids.values().any(|kid| there(&kid)) {
            let all = left::found(git_dir).len();
            let under = git_dir.join(left::UNDER);
            left::say_at_exit(said::in_all(all, &under), Vec::new());
        }
    }
}

impl Drop for Inner {
    /// The session ends: a tree goes when its commit was taken, or when it
    /// holds no work of its own.
    fn drop(&mut self) {
        let Some((main, ..)) = self.home.clone() else {
            return;
        };
        let mut running = Vec::new();
        for (agent, kid) in &self.kids {
            if kid.problem.is_some() || !kid.path.exists() {
                continue;
            }
            match &kid.sealed {
                None if untouched(&kid.path, &kid.base) => remove(&main, &kid.path),
                None => running.push((*agent, kid.path.as_path())),
                // With no commit of it to have been taken, a tree goes only
                // from where it began.
                Some(sealed)
                    if !kid.keep
                        && self.untaken(*agent, kid).is_none()
                        && (sealed.commit.is_some() || moved(&kid.path, &kid.base).is_none()) =>
                {
                    remove(&main, &kid.path);
                }
                Some(_) => {}
            }
        }
        self.say_kept(&running);
    }
}
