//! `writfold trees list | show | rm | prune` (#1440): the children's trees
//! kept in this work tree, with no session and no model. A tree whose
//! session lives is left alone; anything else goes when it loses nothing, or
//! when the operator says so.
use super::{ending, left, read, short, write};
use crate::quoted::quoted;
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, IsTerminal as _, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::SystemTime;

const USAGE: &str = "usage: writfold trees list | show ID | rm ID [--yes] | prune";

/// The most paths `show` names.
const SHOWN: usize = 50;

/// The work tree the command runs in, and its repository's private
/// directory.
struct Here {
    main: PathBuf,
    git_dir: PathBuf,
}

/// What a kept tree holds, as it is now.
struct Held {
    id: String,
    path: PathBuf,
    /// The session's lock; `None` while a session holds it.
    lock: Option<File>,
    base: Option<String>,
    head: Option<String>,
    /// Lines of `git status`: changed, untracked, ignored.
    changed: Vec<String>,
    untracked: Vec<String>,
    ignored: Vec<String>,
    /// No change, no other file, nothing in a submodule's folder.
    clean: bool,
}

impl Held {
    fn read(path: PathBuf) -> Self {
        let id = path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let lock = left::of(&path).and_then(|(under, session)| left::lock(under, session));
        let listed = ending::status(&path);
        let clean = listed.as_ref().is_ok_and(String::is_empty) && ending::submodules_empty(&path);
        let status = listed.unwrap_or_default();
        let of = |start: &str| -> Vec<String> {
            let lines = status.lines().filter(|line| line.starts_with(start));
            lines
                .filter_map(|line| line.get(3..))
                .map(str::to_owned)
                .collect()
        };
        let (untracked, ignored) = (of("??"), of("!!"));
        let changed = (status.lines())
            .filter(|line| !line.starts_with("??") && !line.starts_with("!!"))
            .filter_map(|line| line.get(3..).or_else(|| line.get(2..)))
            .map(str::to_owned)
            .collect();
        Self {
            base: left::recorded(&path),
            head: read(&path, &["rev-parse", "HEAD"]).ok(),
            clean,
            id,
            path,
            lock,
            changed,
            untracked,
            ignored,
        }
    }

    /// The commit made on top of what the tree started from.
    fn committed(&self) -> Option<(&str, &str)> {
        match (&self.base, &self.head) {
            (Some(base), Some(head)) if base != head => Some((base, head)),
            _ => None,
        }
    }

    /// Removing it loses nothing: nothing was done in it.
    fn empty(&self) -> bool {
        self.clean && self.base.is_some() && self.base == self.head
    }

    fn state(&self) -> String {
        if self.lock.is_none() {
            return "in use by a running session".to_owned();
        }
        if self.head.is_none() {
            return "cannot be read".to_owned();
        }
        let uncommitted = !self.changed.is_empty() || !self.untracked.is_empty();
        match (self.committed(), uncommitted, &self.base) {
            (Some((_, head)), false, _) => format!("commit {}, not adopted", short(head)),
            (Some((_, head)), true, _) => {
                format!("commit {} and uncommitted work", short(head))
            }
            (None, true, _) => "uncommitted work".to_owned(),
            (None, false, None) => "what it started from is not recorded".to_owned(),
            (None, false, Some(_)) if !self.clean => "ignored files only".to_owned(),
            (None, false, Some(_)) => "nothing of its own".to_owned(),
        }
    }
}

fn age(path: &Path) -> String {
    let since = std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|at| SystemTime::now().duration_since(at).ok());
    let Some(seconds) = since.map(|since| since.as_secs()) else {
        return "age unknown".to_owned();
    };
    match seconds {
        0..3600 => format!("{} min old", seconds / 60),
        3600..172_800 => format!("{} h old", seconds / 3600),
        _ => format!("{} days old", seconds / 86_400),
    }
}

/// The bytes of the files under `path`, no link followed.
fn bytes(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    let entries = std::fs::read_dir(path).into_iter().flatten();
    entries
        .filter_map(Result::ok)
        .map(|entry| bytes(&entry.path()))
        .sum()
}

fn size(path: &Path) -> String {
    match bytes(path) {
        all @ 0..1_000_000 => format!("{} kB", all.div_ceil(1000)),
        all => format!("{} MB", all / 1_000_000),
    }
}

impl Here {
    fn found() -> Result<Self, String> {
        let cwd = std::env::current_dir().map_err(|why| why.to_string())?;
        let ask = |what: &str| {
            read(&cwd, &["rev-parse", "--path-format=absolute", what])
                .map(PathBuf::from)
                .map_err(|_no_repository| "this is not in a Git work tree".to_owned())
        };
        Ok(Self {
            main: ask("--show-toplevel")?,
            git_dir: ask("--git-common-dir")?,
        })
    }

    /// The trees of the repository: those in its private directory, and
    /// those Git lists under such a folder elsewhere, as earlier releases
    /// made them under the KB's.
    fn paths(&self) -> Vec<PathBuf> {
        let mut paths = left::found(&self.git_dir);
        let listed = write(&self.main, &["worktree", "list", "--porcelain"]);
        let listed = listed.unwrap_or_default();
        paths.extend(listed.split("\n\n").filter_map(left::listed));
        paths.into_iter().collect()
    }

    /// The folders that hold trees or what is noted beside them.
    fn folders(&self) -> BTreeSet<PathBuf> {
        let mut folders: BTreeSet<PathBuf> = (self.paths().iter())
            .filter_map(|path| path.parent().map(Path::to_owned))
            .collect();
        folders.insert(self.git_dir.join(left::UNDER));
        folders.insert(self.git_dir.join("writfold/trees"));
        folders
    }

    /// The kept tree named `id`, or at the path `id`; no other is taken.
    fn tree(&self, id: &str) -> Result<Held, String> {
        let named = |path: &PathBuf| {
            path.as_os_str() == id || path.file_name().is_some_and(|name| name == id)
        };
        let mut paths: Vec<PathBuf> = self.paths().into_iter().filter(named).collect();
        match (paths.pop(), paths.is_empty()) {
            (Some(path), true) => Ok(Held::read(path)),
            (Some(last), false) => {
                paths.push(last);
                let all: Vec<String> = (paths.iter())
                    .map(|path| quoted(&path.display().to_string()).to_string())
                    .collect();
                Err(format!(
                    "more than one kept tree is named {}: {}; give the path of one",
                    quoted(id),
                    all.join(", ")
                ))
            }
            (None, _) => Err(format!(
                "no kept tree is named {}; `writfold trees list` names them",
                quoted(id)
            )),
        }
    }

    fn list(&self, out: &mut impl Write) -> io::Result<()> {
        let paths = self.paths();
        if paths.is_empty() {
            return writeln!(out, "no child's tree is kept here");
        }
        for path in paths {
            let held = Held::read(path);
            writeln!(
                out,
                "{}  {}  {}\n    {} changed, {} untracked, {} ignored  {}  {}",
                quoted(&held.id),
                age(&held.path),
                held.state(),
                held.changed.len(),
                held.untracked.len(),
                held.ignored.len(),
                size(&held.path),
                quoted(&held.path.display().to_string()),
            )?;
        }
        Ok(())
    }

    fn show(&self, held: &Held, out: &mut impl Write) -> io::Result<()> {
        writeln!(out, "{}: {}", quoted(&held.id), held.state())?;
        writeln!(out, "path: {}", quoted(&held.path.display().to_string()))?;
        let mut paths = Vec::new();
        if let Some((base, head)) = held.committed() {
            let listed = read(&held.path, &["diff", "--name-only", base, head]);
            let listed = listed.unwrap_or_default();
            paths.extend(
                listed
                    .lines()
                    .map(|path| format!("committed  {}", quoted(path))),
            );
        }
        for (what, names) in [
            ("changed    ", &held.changed),
            ("untracked  ", &held.untracked),
            ("ignored    ", &held.ignored),
        ] {
            paths.extend(names.iter().map(|path| format!("{what}{}", quoted(path))));
        }
        for path in paths.iter().take(SHOWN) {
            writeln!(out, "  {path}")?;
        }
        if paths.len() > SHOWN {
            writeln!(out, "  and {} more", paths.len() - SHOWN)?;
        }
        if let Some(head) = &held.head
            && held.base.as_ref() != Some(head)
            && !ending::in_a_ref(&held.path, head)
        {
            writeln!(out, "its HEAD ({}) is in no branch", short(head))?;
        }
        if let Some((base, head)) = held.committed() {
            let pick = ending::picked(&held.path, base, head);
            writeln!(out, "take the commit: git cherry-pick -n {pick}")?;
        }
        if !held.clean {
            writeln!(
                out,
                "what no commit holds is only in the tree: copy it from there"
            )?;
        }
        Ok(())
    }

    /// Remove `held`, whose lock the caller holds, and its session's lock
    /// file where that has no tree left.
    fn remove(&self, held: &Held) -> Result<(), String> {
        ending::remove(&self.main, &held.path);
        if held.path.exists() {
            return Err(format!("{} could not be removed", quoted(&held.id)));
        }
        if let Some((under, session)) = left::of(&held.path) {
            let other = self
                .paths()
                .iter()
                .any(|path| left::of(path) == Some((under, session)));
            if !other {
                let locks = under.with_file_name("tree-locks");
                std::fs::remove_file(locks.join(session)).unwrap_or_default();
            }
        }
        Ok(())
    }

    fn rm(&self, id: &str, yes: bool, out: &mut impl Write) -> Result<(), String> {
        let held = self.tree(id)?;
        if held.lock.is_none() {
            return Err(format!(
                "{} is in use by a running session: nothing removed",
                quoted(&held.id)
            ));
        }
        let told = |why: io::Error| why.to_string();
        if !held.empty() {
            self.show(&held, out).map_err(told)?;
            if !yes && !asked(out).map_err(told)? {
                return Err("not removed; `--yes` removes it without asking".to_owned());
            }
        }
        self.remove(&held)?;
        writeln!(out, "removed {}", quoted(&held.id)).map_err(told)
    }

    /// Remove what loses nothing, and what is left beside trees that are
    /// gone. No tree goes for its age.
    fn prune(&self, out: &mut impl Write) -> Result<(), String> {
        let told = |why: io::Error| why.to_string();
        let mut kept = 0_usize;
        for path in self.paths() {
            let held = Held::read(path);
            // A commit a ref of yours holds is not lost with the tree.
            let referred =
                (held.committed()).is_some_and(|(_, head)| ending::in_a_ref(&held.path, head));
            if held.lock.is_some() && (held.empty() || (held.clean && referred)) {
                self.remove(&held)?;
                writeln!(out, "removed {}", quoted(&held.id)).map_err(told)?;
            } else {
                kept = kept.saturating_add(1);
            }
        }
        self.orphans(out).map_err(told)?;
        writeln!(out, "{kept} kept; `writfold trees list` shows them").map_err(told)
    }

    /// The notes of trees that are gone, and the locks of sessions that have
    /// no tree and do not run.
    fn orphans(&self, out: &mut impl Write) -> io::Result<()> {
        let trees = self.paths();
        for under in self.folders() {
            for entry in std::fs::read_dir(&under).into_iter().flatten().flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let of = left::BESIDE.iter().find_map(|end| name.strip_suffix(end));
                if of.is_some_and(|of| !under.join(of).is_dir()) {
                    std::fs::remove_file(entry.path())?;
                    writeln!(out, "removed the note {}", quoted(&name))?;
                }
            }
        }
        let locks: BTreeSet<PathBuf> = (self.folders().iter())
            .map(|under| under.with_file_name("tree-locks"))
            .collect();
        for folder in locks {
            for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                let session = entry.file_name().to_string_lossy().into_owned();
                let under = folder.with_file_name("child-trees");
                let has_tree = trees.iter().any(|path| {
                    left::of(path).is_some_and(|(at, of)| {
                        at.with_file_name("tree-locks") == folder && of == session
                    })
                });
                // Held while it is removed, so no session holds it.
                if !has_tree && let Some(_lock) = left::lock(&under, &session) {
                    std::fs::remove_file(entry.path())?;
                    writeln!(out, "removed the lock of {}", quoted(&session))?;
                }
            }
        }
        Ok(())
    }
}

/// A plain question; only a terminal answers it.
fn asked(out: &mut impl Write) -> io::Result<bool> {
    if !io::stdin().is_terminal() {
        return Ok(false);
    }
    write!(out, "remove it and what is listed? [y/N] ")?;
    out.flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(matches!(answer.trim(), "y" | "Y" | "yes"))
}

fn run(args: &[&str], out: &mut impl Write) -> Result<(), String> {
    let told = |why: io::Error| why.to_string();
    match args {
        ["list"] => Here::found()?.list(out).map_err(told),
        ["show", id] => {
            let here = Here::found()?;
            let held = here.tree(id)?;
            here.show(&held, out).map_err(told)
        }
        ["rm", id] => Here::found()?.rm(id, false, out),
        ["rm", id, "--yes"] | ["rm", "--yes", id] => Here::found()?.rm(id, true, out),
        ["prune"] => Here::found()?.prune(out),
        _ => Err(USAGE.to_owned()),
    }
}

/// `trees` and its verb, or none when the line is another's.
pub fn main_with(args: &[String]) -> Option<ExitCode> {
    let (first, rest) = args.split_first()?;
    if first != "trees" {
        return None;
    }
    let rest: Vec<&str> = rest.iter().map(String::as_str).collect();
    Some(match run(&rest, &mut io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "stderr itself failed; nowhere to report"
            )]
            let _ = writeln!(io::stderr().lock(), "writfold: {why}");
            ExitCode::FAILURE
        }
    })
}
