//! How the work tree stands (#949): one `git status` on a thread of its
//! own when the session starts, after a call that can change the tree and
//! when a turn ends. Never on a timer. At most one runs; asked again while
//! it runs, it runs once more after.
use crate::wake::Post;
use std::{
    collections::BTreeSet,
    io::Read,
    path::Path,
    process::{Child, Stdio},
    sync::mpsc::{self, Receiver, Sender},
    time::Duration,
};
use writfold_harness::{
    event::{Tree, View},
    id::{AgentId, CallId},
};
use writfold_runtime::git::host;
use writfold_runtime::git::start::{self, Does, GitCommand};

/// How long Git may take before the tree is said not to be counted.
const LIMIT: Duration = Duration::from_secs(2);
/// The tools whose calls can change the tree.
const CHANGING: [&str; 8] = [
    "edit", "run", "adopt", "commit", "worktree", "deliver", "publish", "kb",
];

/// Asks for a reading when what happened calls for one.
pub(super) struct Watch {
    ask: Sender<()>,
    /// Calls that run and can change the tree.
    open: BTreeSet<CallId>,
}

impl Watch {
    /// A reader of `cwd` that says what it finds to `seen`. It ends with
    /// the watch.
    pub(super) fn over(cwd: &Path, seen: Post<Vec<View>>) -> Self {
        let (ask, asked) = mpsc::channel();
        let cwd = cwd.to_owned();
        writfold_runtime::threads::spawn_named("tree", move || read_on(&asked, &cwd, &seen));
        let watch = Watch {
            ask,
            open: BTreeSet::new(),
        };
        watch.look();
        watch
    }

    #[expect(
        clippy::let_underscore_must_use,
        reason = "a reader that has gone leaves the line as it was"
    )]
    fn look(&self) {
        let _ = self.ask.send(());
    }

    pub(super) fn follow(&mut self, views: &[View]) {
        if self.due(views) {
            self.look();
        }
    }

    fn due(&mut self, views: &[View]) -> bool {
        let mut due = false;
        for view in views {
            match view {
                View::CallStarted { call, tool, .. } if CHANGING.contains(&tool.as_str()) => {
                    self.open.insert(*call);
                }
                View::CallFinished { call, .. } => due |= self.open.remove(call),
                View::TurnEnded { .. } => due = true,
                _ => {}
            }
        }
        due
    }
}

fn read_on(asked: &Receiver<()>, cwd: &Path, seen: &Post<Vec<View>>) {
    let mut told = false;
    while asked.recv().is_ok() {
        // Every question so far has the one answer.
        while asked.try_recv().is_ok() {}
        let tree = (command(cwd).ok())
            .filter(|_| host::reads_safely(cwd))
            .map_or(Tree::Unknown, |git| read(git, LIMIT));
        let mut views = vec![View::Tree(tree)];
        if let Some(text) = host::refused(cwd).filter(|_| !std::mem::replace(&mut told, true)) {
            let agent = AgentId::MAIN;
            views.push(View::Notice { agent, text });
        }
        if seen.send(views).is_err() {
            return;
        }
    }
}

pub(crate) fn command(cwd: &Path) -> Result<GitCommand, String> {
    let does = Does::Tree(crate::filters::programs());
    let mut git = start::operator(cwd, does, "status")?;
    git.args(["--porcelain=v2", "--branch", "-z"])
        .arg("--untracked-files=normal");
    Ok(git)
}

/// What `git` says within `limit`; past it, the process is ended.
pub(crate) fn read(mut git: GitCommand, limit: Duration) -> Tree {
    git.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    heard(git.spawn().ok(), limit)
}

/// What a started command says of the tree within `limit`.
fn heard(spawned: Option<Child>, limit: Duration) -> Tree {
    let Some(mut child) = spawned else {
        return Tree::Unknown;
    };
    let (done, wait) = mpsc::channel();
    let reader = child.stdout.take().map(|mut out| {
        std::thread::spawn(move || {
            let mut said = Vec::new();
            let read = out.read_to_end(&mut said);
            drop(done.send(read.map(|_| said)));
        })
    });
    let said = wait.recv_timeout(limit);
    if said.is_err() {
        drop(child.kill());
    }
    let ended = child.wait();
    if let Some(reader) = reader {
        drop(reader.join());
    }
    match said {
        Err(_) => Tree::Uncounted,
        Ok(Ok(said)) if ended.is_ok_and(|status| status.success()) => {
            counted(&String::from_utf8_lossy(&said))
        }
        Ok(_) => Tree::Unknown,
    }
}

/// The counts in `--porcelain=v2 --branch -z`: an entry ends in NUL, and a
/// rename's (`2 …`) is followed by the old path as an entry of its own.
fn counted(said: &str) -> Tree {
    let (mut changed, mut ahead, mut behind) = (0_u64, 0, 0);
    let mut entries = said.split('\0').filter(|entry| !entry.is_empty());
    while let Some(entry) = entries.next() {
        if let Some(away) = entry.strip_prefix("# branch.ab ") {
            let count = |sign: char| {
                (away.split(' '))
                    .find_map(|part| part.strip_prefix(sign)?.parse().ok())
                    .unwrap_or(0)
            };
            (ahead, behind) = (count('+'), count('-'));
        } else if !entry.starts_with('#') {
            changed = changed.saturating_add(1);
            if entry.starts_with("2 ") {
                entries.next();
            }
        }
    }
    Tree::Counted {
        changed,
        ahead,
        behind,
    }
}

#[cfg(test)]
mod tests;
