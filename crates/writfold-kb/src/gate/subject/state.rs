//! The subject as its work tree stands, from one look: `status` for HEAD
//! and the paths that differ from it, the index for everything else, and
//! one `hash-object` over the regular files that differ.
//!
//! The tree HEAD has is not asked for: a path `status` does not list is in
//! HEAD as it is in the index, and a listed one carries HEAD's mode and
//! object in its entry. Only while a merge is not settled, when an entry
//! carries the merge's stages and not HEAD, is `ls-tree` asked.
//!
//! The index also names the paths Git was told not to look at
//! (`update-index --assume-unchanged`, `--skip-worktree`), which `status`
//! never lists. One in scope is looked at here as a dirty path is, and
//! counts with its file's own kind and bytes when they differ from what is
//! committed. A path sparse checkout left out (left alone, and no file) is
//! as committed.
use super::look::{Look, Seen};
use super::{Kind, Snapshot, Subject};
use crate::error::{KbError, Result};
use crate::workspace::{CANCELLED, budgets};
use std::collections::{BTreeMap, BTreeSet};
use writfold_runtime::git::start::Programs;
use writfold_runtime::git::{
    GateEntry, GitExecutable, IndexEntry, KbDirty, KbStatus, gate_hash_paths, gate_index,
    gate_ls_tree,
};

/// What the look found to differ from HEAD's tree.
struct Found<'a> {
    dirty: Vec<(String, Option<String>)>,
    kinds: BTreeMap<String, Kind>,
    hidden: Vec<(String, &'static str)>,
    /// The regular files still to hash, each with its kind; a hidden one
    /// with its index entry.
    files: Vec<(String, Kind, Option<&'a IndexEntry>)>,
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
    fn listed(&mut self, entry: &KbDirty, seen: Seen) {
        let path = entry.path.clone();
        match seen {
            Seen::Gone => self.is(path, Kind::File, None),
            Seen::Other => self.is(path, Kind::File, Some(OTHER.to_owned())),
            // Git names a repository it does not track as a folder
            // (`lib/`), and would add it as the path without the stroke.
            Seen::Object(Kind::Submodule, id) => {
                let path = path.trim_end_matches('/').to_owned();
                self.is(path, Kind::Submodule, Some(id));
            }
            Seen::Object(kind, id) => self.is(path, kind, Some(id)),
            Seen::Bytes(kind) => self.files.push((path, kind, None)),
        }
    }

    /// A path Git was told not to look at, as the look saw it: nothing
    /// when it is as the index holds it.
    fn unseen(&mut self, entry: &'a IndexEntry, seen: Seen) {
        let held = (Kind::of(entry.mode), entry.id.as_str());
        let (kind, id) = match seen {
            // Left out, as sparse checkout leaves a file out.
            Seen::Gone if entry.skipped => return,
            Seen::Object(kind, id) if (kind, id.as_str()) == held => return,
            Seen::Bytes(kind) => return self.files.push((entry.path.clone(), kind, Some(entry))),
            Seen::Gone => (Kind::File, None),
            Seen::Other => (Kind::File, Some(OTHER.to_owned())),
            Seen::Object(kind, id) => (kind, Some(id)),
        };
        self.hidden.push((entry.path.clone(), marks_off(entry)));
        self.is(entry.path.clone(), kind, id);
    }

    /// Hash the regular files in one Git start; a hidden one whose kind
    /// and bytes are as the index holds them is nothing.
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
        for ((path, kind, hidden), id) in files.into_iter().zip(ids) {
            if let Some(entry) = hidden {
                if (kind, id.as_str()) == (Kind::of(entry.mode), entry.id.as_str()) {
                    continue;
                }
                self.hidden.push((path.clone(), marks_off(entry)));
            }
            self.is(path, kind, Some(id));
        }
        // A path taken out of the index and left in the tree is listed
        // twice.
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

/// HEAD's tree from the index and the status of one look: the index's
/// entry for a path the status does not list, HEAD's own for one it does.
fn head_tree(index: &[IndexEntry], dirty: &[KbDirty], listed: &BTreeSet<&str>) -> Vec<GateEntry> {
    let same = (index.iter())
        .filter(|e| !listed.contains(e.path.as_str()))
        .map(|e| (e.path.clone(), e.id.clone(), e.mode));
    let differ = dirty.iter().filter_map(|d| {
        let (mode, id) = d.head.as_ref()?;
        Some((d.path.clone(), id.clone(), *mode))
    });
    same.chain(differ)
        .map(|(path, id, mode)| GateEntry { path, id, mode })
        .collect()
}

/// The snapshot of `subject` whose status is `status`. Only paths `wanted`
/// accepts are looked at.
pub(super) fn read(
    git: &GitExecutable<'_>,
    subject: &Subject,
    wanted: &dyn Fn(&str) -> bool,
    status: KbStatus,
) -> Result<Snapshot> {
    let commit = status
        .head
        .ok_or_else(|| KbError::Refused(format!("{} has no commit yet", subject.top.display())))?;
    let index = gate_index(git, subject.reads(), budgets()?, &CANCELLED)?;
    let listed: BTreeSet<&str> = (status.dirty.iter())
        .map(|d| d.path.trim_end_matches('/'))
        .collect();
    let settled = !status.unmerged && index.iter().all(|e| e.stage == 0);
    let tree = match settled {
        true => head_tree(&index, &status.dirty, &listed),
        false => gate_ls_tree(git, &subject.git_dir, &commit, budgets()?, &CANCELLED)?,
    };
    let (tree, kinds) = super::entries(tree);
    let mut found = Found {
        dirty: Vec::new(),
        kinds,
        hidden: Vec::new(),
        files: Vec::new(),
    };
    let mut look = Look::new(git, subject, commit.as_str());
    for entry in status.dirty.iter().filter(|d| wanted(&d.path)) {
        found.listed(entry, look.at(entry)?);
    }
    let marked = |e: &&IndexEntry| (e.assumed || e.skipped) && e.stage == 0;
    // Also one the status lists for what is staged: its file is not
    // looked at by Git either.
    for entry in index.iter().filter(marked).filter(|e| wanted(&e.path)) {
        found.unseen(entry, look.hidden(entry)?);
    }
    found.hash(git, subject)?;
    Ok(Snapshot {
        commit,
        tree,
        dirty: found.dirty,
        kinds: found.kinds,
        hidden: found.hidden,
        others: super::super::repos::Trees::new(),
    })
}

/// What stands for a pipe, a socket or a device: nothing Git can store.
const OTHER: &str = "not-a-file";
