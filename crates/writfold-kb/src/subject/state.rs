//! The subject as its work tree stands, from one look: `status` for HEAD
//! and the paths that differ from it, `ls-tree` for HEAD's tree, the index
//! for the paths Git was told not to look at, and one `hash-object` over
//! the regular files that differ.
//!
//! `update-index --assume-unchanged` and `--skip-worktree` keep a tracked
//! path out of `status`, whatever its file holds; the index names such
//! paths (`ls-files -v`). One in scope is looked at here as a dirty path
//! is, and counts with its file's own kind and bytes when they are not
//! what the status shows them to be. A path sparse checkout left out
//! (left alone, and no file) is as the index holds it, and is told apart:
//! a command that runs here does not see it.
//!
//! The index is read for the marks only. It cannot stand for HEAD's tree:
//! a path marked to be added (`add -N`) is in the index and not in HEAD,
//! Git's comparison of the two leaves it out by design, and a mark keeps
//! the file's own entry out of the status as well (#1562).
use super::look::{Look, Seen};
use super::{Kind, Snapshot, Subject};
use crate::error::{KbError, Result};
use crate::workspace::look::SharedLook;
use crate::workspace::{CANCELLED, budgets};
use std::collections::{BTreeMap, BTreeSet};
use writfold_runtime::git::start::Programs;
use writfold_runtime::git::{
    GitExecutable, IndexEntry, KbDirty, KbStatus, gate_hash_paths, gate_index, gate_ls_tree,
};

/// A path Git was told not to look at, and what the status shows its file
/// to be: the index's entry, and for a path the status does not list also
/// HEAD's (`None` within: HEAD has no such path).
struct Marked<'a> {
    entry: &'a IndexEntry,
    head: Option<Option<(Kind, String)>>,
}

impl Marked<'_> {
    /// Whether a file of `kind` with object `id` is what the status shows.
    fn shows(&self, kind: Kind, id: &str) -> bool {
        let held = (Kind::of(self.entry.mode), self.entry.id.as_str());
        let as_head = |head: &Option<(Kind, String)>| {
            head.as_ref().map(|(kind, id)| (*kind, id.as_str())) == Some((kind, id))
        };
        (kind, id) == held && self.head.as_ref().is_none_or(as_head)
    }
}

/// What the look found to differ from HEAD's tree.
struct Found<'a> {
    dirty: Vec<(String, Option<String>)>,
    kinds: BTreeMap<String, Kind>,
    hidden: Vec<(String, &'static str)>,
    left_out: Vec<String>,
    /// The regular files still to hash, each with its kind; a marked one
    /// with what the status shows of it.
    files: Vec<(String, Kind, Option<Marked<'a>>)>,
}

impl<'a> Found<'a> {
    /// `path` is now of `kind` with object `id` (`None`: not there). What
    /// the tree said of it is past.
    fn is(&mut self, path: String, kind: Kind, id: Option<String>) {
        self.kinds.remove(&path);
        if kind != Kind::File {
            self.kinds.insert(path.clone(), kind);
        }
        self.dirty.push((path, id));
    }

    /// A path the status lists, as the look saw it.
    fn listed(&mut self, entry: &KbDirty, seen: Seen, marked: Option<&IndexEntry>) {
        let path = entry.path.clone();
        match (seen, marked) {
            // Left out, as sparse checkout leaves a file out: the path is
            // as the index holds it, which is what a commit would record.
            (Seen::Gone, Some(held)) if held.skipped => {
                self.left_out.push(path.clone());
                self.is(path, Kind::of(held.mode), Some(held.id.clone()));
            }
            (Seen::Gone, _) => self.is(path, Kind::File, None),
            (Seen::Other, _) => self.is(path, Kind::File, Some(OTHER.to_owned())),
            // Git names a repository it does not track as a folder
            // (`lib/`), and would add it as the path without the stroke.
            (Seen::Object(Kind::Submodule, id), _) => {
                let path = path.trim_end_matches('/').to_owned();
                self.is(path, Kind::Submodule, Some(id));
            }
            (Seen::Object(kind, id), _) => self.is(path, kind, Some(id)),
            (Seen::Bytes(kind), _) => self.files.push((path, kind, None)),
        }
    }

    /// A path Git was told not to look at, as the look saw it: nothing
    /// when it is what the status shows it to be.
    fn unseen(&mut self, marked: Marked<'a>, seen: Seen) {
        let entry = marked.entry;
        let (kind, id) = match seen {
            // Left out, as sparse checkout leaves a file out: as HEAD has
            // it, and no file for a command to see. One the status lists
            // is counted there, and one only marked to be added is in no
            // commit.
            Seen::Gone if entry.skipped => {
                let committed = matches!(marked.head, Some(Some(_)));
                return self.left_out.extend(committed.then(|| entry.path.clone()));
            }
            Seen::Object(kind, id) if marked.shows(kind, &id) => return,
            Seen::Bytes(kind) => {
                return self.files.push((entry.path.clone(), kind, Some(marked)));
            }
            Seen::Gone => (Kind::File, None),
            Seen::Other => (Kind::File, Some(OTHER.to_owned())),
            Seen::Object(kind, id) => (kind, Some(id)),
        };
        self.hidden.push((entry.path.clone(), marks_off(entry)));
        self.is(entry.path.clone(), kind, id);
    }

    /// Hash the regular files in one Git start; a marked one whose kind
    /// and bytes are what the status shows is nothing.
    fn hash(&mut self, git: &GitExecutable<'_>, subject: &Subject) -> Result<()> {
        let files = std::mem::take(&mut self.files);
        let paths: Vec<String> = files.iter().map(|(path, _, _)| path.clone()).collect();
        let ids = gate_hash_paths(
            git,
            &subject.git_dir,
            &subject.top,
            Programs::Checked,
            &paths,
            budgets()?,
            &CANCELLED,
        )?;
        for ((path, kind, marked), id) in files.into_iter().zip(ids) {
            if let Some(marked) = marked {
                if marked.shows(kind, &id) {
                    continue;
                }
                self.hidden.push((path.clone(), marks_off(marked.entry)));
            }
            self.is(path, kind, Some(id));
        }
        // A path taken out of the index and left in the tree is listed
        // twice, and a marked one that is listed is looked at twice.
        self.dirty.sort();
        self.dirty.dedup();
        Ok(())
    }
}

/// The flags of `git update-index` that take the marks off `entry`.
fn marks_off(entry: &IndexEntry) -> &'static str {
    match (entry.assumed, entry.skipped) {
        (true, true) => "--no-assume-unchanged --no-skip-worktree",
        (_, true) => "--no-skip-worktree",
        _ => "--no-assume-unchanged",
    }
}

/// The snapshot of `subject` whose status is `status`. Only paths `wanted`
/// accepts are looked at. When `look` is given, immutable commit trees and
/// SHA-256-verified index listings are reused within the command (#1760).
pub(super) fn read(
    git: &GitExecutable<'_>,
    subject: &Subject,
    wanted: &dyn Fn(&str) -> bool,
    status: KbStatus,
    look: Option<&SharedLook>,
) -> Result<Snapshot> {
    let commit = status
        .head
        .ok_or_else(|| KbError::Refused(format!("{} has no commit yet", subject.top.display())))?;
    let listed = match look {
        Some(look) => look.ls_tree(git, &subject.git_dir, &commit)?,
        None => gate_ls_tree(git, &subject.git_dir, &commit, budgets()?, &CANCELLED)?,
    };
    let (tree, kinds) = super::entries(listed);
    let index = match look {
        Some(look) => look.index_entries(git, subject.reads())?,
        None => gate_index(git, subject.reads(), budgets()?, &CANCELLED)?,
    };
    let marked: BTreeMap<&str, &IndexEntry> = (index.iter())
        .filter(|e| (e.assumed || e.skipped) && e.stage == 0 && wanted(&e.path))
        .map(|e| (e.path.as_str(), e))
        .collect();
    let shown: BTreeSet<&str> = (status.dirty.iter())
        .filter(|_| !marked.is_empty())
        .map(|d| d.path.as_str())
        .collect();
    // What HEAD holds of a marked path the status does not list, read
    // before the look takes the kinds of the dirty paths away.
    let objects: BTreeMap<&str, &str> = (tree.iter())
        .filter(|_| !marked.is_empty())
        .map(|(path, id)| (path.as_str(), id.as_str()))
        .collect();
    let at_head = |path: &str| {
        let id = (*objects.get(path)?).to_owned();
        Some((kinds.get(path).copied().unwrap_or(Kind::File), id))
    };
    let unseen: Vec<Marked<'_>> = (marked.values())
        .map(|entry| Marked {
            entry,
            head: (!shown.contains(entry.path.as_str())).then(|| at_head(&entry.path)),
        })
        .collect();
    // What the last commit or the index registers, however it stands.
    let linked = |e: &&IndexEntry| e.mode == 0o160_000;
    let registered: BTreeSet<String> = (submodules(&kinds).into_iter())
        .chain(index.iter().filter(linked).map(|e| e.path.clone()))
        .collect();
    let mut found = Found {
        dirty: Vec::new(),
        kinds,
        hidden: Vec::new(),
        left_out: Vec::new(),
        files: Vec::new(),
    };
    let mut look = Look::new(git, subject, commit.as_str());
    for entry in status.dirty.iter().filter(|d| wanted(&d.path)) {
        let held = marked.get(entry.path.as_str()).copied();
        found.listed(entry, look.at(entry)?, held);
    }
    for one in unseen {
        let seen = look.hidden(one.entry)?;
        found.unseen(one, seen);
    }
    found.hash(git, subject)?;
    Ok(Snapshot {
        commit,
        tree,
        dirty: found.dirty,
        kinds: found.kinds,
        hidden: found.hidden,
        left_out: found.left_out,
        registered: registered.into_iter().collect(),
        others: super::repos::Trees::new(),
        kb_runs_prefix: subject.kb_runs_prefix.clone(),
    })
}

/// The paths of `kinds` that are submodules.
pub(super) fn submodules(kinds: &BTreeMap<String, Kind>) -> Vec<String> {
    let of = |(path, kind): (&String, &Kind)| (*kind == Kind::Submodule).then(|| path.clone());
    kinds.iter().filter_map(of).collect()
}

/// What stands for a pipe, a socket or a device: nothing Git can store.
const OTHER: &str = "not-a-file";
