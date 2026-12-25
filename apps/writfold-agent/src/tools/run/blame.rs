//! Whose each observed change is (#954): what the command could have made,
//! judged as its own, and what its containment rules out, told apart. The
//! decision is the proved `native::run::could`; what was bound writable is
//! the host's, and said here.
use super::*;
use crate::{roots::Roots, work::Session};
use std::path::Path;
use writfold_runtime::contain::sandbox::Folders;

/// What one command changed, sorted.
pub(super) struct Observed {
    /// Its own changes, judged.
    pub attributed: Attribution,
    /// The paths it could have changed.
    pub own: Vec<PathBuf>,
    /// Those it could not.
    pub elsewhere: Vec<PathBuf>,
    /// The ignored folders that were not looked at.
    pub unseen: Vec<PathBuf>,
    /// The files written again with the bytes they had (#955).
    pub same: usize,
    /// Whether the tree before it was the last command's (#536).
    pub cached: bool,
    /// Why the changes are unknown, said only when they are (#1065).
    pub why: unknown::Why,
}

/// A work folder and what it held before the command.
pub(super) type Before = (PathBuf, Arc<inventory::Inventory>);

/// One command's changes over two places, judged as one: the worse word
/// stands, and counts add up.
fn worse(one: Attribution, other: Attribution) -> Attribution {
    use Attribution::{Beside, Changed, Clean, Unknown, Violation};
    match (one, other) {
        (Violation, _) | (_, Violation) => Violation,
        (Unknown, _) | (_, Unknown) => Unknown,
        // Under a command that was not contained nothing is its own.
        (Beside(a), Beside(b) | Changed(b)) | (Changed(a), Beside(b)) => {
            Beside(a.saturating_add(b))
        }
        (Beside(n), Clean) | (Clean, Beside(n)) => Beside(n),
        (Changed(a), Changed(b)) => Changed(a.saturating_add(b)),
        (Changed(n), Clean) | (Clean, Changed(n)) => Changed(n),
        (Clean, Clean) => Clean,
    }
}

/// How the command was bound: the facts `bwrap` was given.
#[derive(Clone, Copy)]
pub(super) struct Mounts<'a> {
    pub tree: &'a Path,
    pub kb: &'a Path,
    pub contained: bool,
    pub write: bool,
    /// The folders it asked to write by name.
    pub folders: &'a [PathBuf],
    /// What it found read-only in the tree and the work folders: the
    /// repositories nested in them.
    pub kept: &'a [PathBuf],
    /// The repositories under ignored folders, which it could write.
    pub watched: &'a repos::Watched,
}

impl Mounts<'_> {
    fn ran(&self) -> Ran {
        match self.contained {
            true => Ran::Contained,
            false => Ran::Open,
        }
    }
}

/// Whether the reserved `path` was bound read-only: the sandbox binds only
/// what exists when the command starts, so not the `.git` of a repository it
/// makes, and a folder above the KB can be renamed away.
fn guarded(
    path: &Path,
    at: &Mounts<'_>,
    (before, after): (&inventory::Inventory, &inventory::Inventory),
) -> bool {
    let there = |path: &Path| {
        let entry = before.entries.get(path)?;
        let link = entry.mode & 0o170_000 == 0o120_000;
        (!link).then_some(entry.ino)
    };
    for name in [".git", ".writfold"] {
        if path.starts_with(name) {
            return there(Path::new(name)).is_some();
        }
    }
    let nested = (at.kept.iter()).filter_map(|kept| kept.strip_prefix(at.tree).ok());
    if nested
        .filter(|kept| path.starts_with(kept))
        .any(|kept| there(kept).is_some())
    {
        return true;
    }
    // The KB is bound over the whole tree from above it.
    if at.tree.starts_with(at.kb) {
        return at.tree != at.kb;
    }
    let Ok(kb) = at.kb.strip_prefix(at.tree) else {
        return false;
    };
    path.starts_with(kb)
        && (kb.ancestors())
            .take_while(|over| !over.as_os_str().is_empty())
            .all(|over| {
                there(over).is_some_and(|ino| after.entries.get(over).is_some_and(|e| e.ino == ino))
            })
}

/// Where a change at `path` landed, for this command.
pub(super) fn place(
    path: &Path,
    at: &Mounts<'_>,
    seen: (&inventory::Inventory, &inventory::Inventory),
) -> Landed {
    let named = (at.folders.iter()).any(|folder| at.tree.join(path).starts_with(folder));
    match landed(path, at.tree, at.kb) {
        Landed::Reserved if (at.write || named) && !guarded(path, at, seen) => Landed::Unguarded,
        // Asked for by name without a write of the tree: writable, and not
        // its to change.
        Landed::Granted if !at.write && named => Landed::Unguarded,
        place => place,
    }
}

impl Run {
    /// What the command changed, seen against what `looked` found first.
    pub(super) fn observed(
        &self,
        (tree, kb): (&Path, &Path),
        (open, write): (bool, bool),
        (more, looked): (&Folders, super::Looked),
        (cut, call): (bool, CallId),
    ) -> Observed {
        let mounts = Mounts {
            tree,
            kb,
            contained: !open,
            write,
            folders: &more.write,
            kept: &more.keep,
            watched: &looked.watched,
        };
        let before = (&looked.before, looked.cached);
        self.attributed(mounts, before, looked.beside, cut, call)
    }

    /// What the command changed in the tree, taken after the kill: never
    /// claimed complete for a stopped command, and against a cached
    /// inventory never attributed when someone else may have made a change
    /// it could have made.
    pub(super) fn attributed(
        &self,
        at: Mounts<'_>,
        (before, cached): (&Arc<inventory::Inventory>, bool),
        beside: Vec<Before>,
        cut: bool,
        call: CallId,
    ) -> Observed {
        let after = Arc::new(inventory::take_after(at.tree, at.kb, before));
        let mut changed = inventory::changed(before, &after);
        let digests = &self.known.digests;
        let same = digests.unchanged(at.tree, (before, &after), &mut changed);
        // In folders the walk leaves out (#1337).
        changed.extend(at.watched.changed());
        let unseen = inventory::unseen(before, &after);
        for path in &changed {
            self.seen.moved(&at.tree.join(path));
        }
        self.known.keep(Arc::clone(&after), self.seen.writes());
        let places: Vec<Landed> = (changed.iter())
            .map(|path| place(path, &at, (before, &after)))
            .collect();
        let (own, elsewhere): (Vec<_>, Vec<_>) = (changed.into_iter().zip(&places))
            .partition(|(_, place)| could(at.contained, at.write, **place));
        let paths =
            |half: Vec<(PathBuf, &Landed)>| half.into_iter().map(|(path, _)| path).collect();
        let (own, elsewhere): (Vec<PathBuf>, Vec<PathBuf>) = (paths(own), paths(elsewhere));
        let unowned = cached && !own.is_empty();
        let mut exact = before.complete && after.complete && !cut && !unowned;
        let ran = at.ran();
        let judged = |places: &[Landed], exact| attribute(places, exact, at.write, ran);
        let mut attributed = match unowned {
            true => judged(&[], false),
            false => judged(&places, exact),
        }
        .own;
        let mut own: Vec<PathBuf> = own;
        let (mut elsewhere, mut absolute) = (elsewhere, Vec::new());
        absolute.extend(own.iter().map(|path| at.tree.join(path)));
        for folder in beside {
            let found = self.beside(at, folder, cut);
            exact &= found.exact;
            attributed = worse(attributed, found.attributed);
            absolute.extend(found.own.iter().cloned());
            own.extend(found.own);
            elsewhere.extend(found.elsewhere);
        }
        (self.seen).shell_changed(call, (at.tree, &absolute), exact);
        Observed {
            why: unknown::Why::of(before, &after, cut),
            attributed,
            own,
            elsewhere,
            unseen,
            same,
            cached,
        }
    }

    /// The work folders this command is given: one that is gone or may no
    /// longer be one is lost, and the command still runs (#1293).
    pub(super) fn work_now(&self, home: Option<&Path>, roots: &Roots) -> Vec<PathBuf> {
        let session = Session {
            tree: &self.tree,
            kb: &self.kb,
            home,
            roots,
        };
        for folder in self.work.list() {
            if crate::work::stale(&folder, session) {
                self.work.lose(&folder);
            }
        }
        self.work.list()
    }

    /// What each work folder holds before a command that may write, and in
    /// `more.keep` the repositories in them, which stay read-only. A folder
    /// too big to look through is lost, and not bound.
    pub(super) fn folders_before(
        &self,
        more: &mut sandbox::Folders,
        kb: &Path,
        writes: bool,
    ) -> Vec<Before> {
        let mut held = Vec::new();
        for folder in more.work.clone().into_iter().filter(|_| writes) {
            let (before, _) = self.known.before((&folder, kb), self.seen.writes(), false);
            let repos = repos::of(&folder, &before);
            if repos.cut {
                self.work.lose(&folder);
                more.work.retain(|kept| *kept != folder);
                continue;
            }
            more.keep.extend(repos.keep);
            self.known.digests.before(&folder, &before);
            held.push((folder, before));
        }
        held
    }

    /// Say in a result which work folders were lost before the command.
    pub(super) fn lost_note(&self, text: &mut String) {
        for folder in self.work.pending() {
            text.push_str(&format!("\nno longer a work folder: {folder}"));
        }
    }

    /// The same over one work folder, its paths told whole.
    fn beside(&self, at: Mounts<'_>, (folder, before): Before, cut: bool) -> Beside {
        let at = Mounts {
            tree: &folder,
            ..at
        };
        let after = inventory::take_after(&folder, at.kb, &before);
        let mut changed = inventory::changed(&before, &after);
        (self.known.digests).unchanged(&folder, (&before, &after), &mut changed);
        for path in &changed {
            self.seen.moved(&folder.join(path));
        }
        let places: Vec<Landed> = (changed.iter())
            .map(|path| place(path, &at, (&before, &after)))
            .collect();
        let exact = before.complete && after.complete && !cut;
        let mut own = Vec::new();
        let mut elsewhere = Vec::new();
        for (path, landed) in changed.iter().zip(&places) {
            match could(at.contained, at.write, *landed) {
                true => own.push(folder.join(path)),
                false => elsewhere.push(folder.join(path)),
            }
        }
        Beside {
            attributed: attribute(&places, exact, at.write, at.ran()).own,
            own,
            elsewhere,
            exact,
        }
    }
}

struct Beside {
    attributed: Attribution,
    own: Vec<PathBuf>,
    elsewhere: Vec<PathBuf>,
    exact: bool,
}
