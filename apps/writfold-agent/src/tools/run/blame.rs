//! Whose each observed change is (#954, #1584, #1740): what the command
//! could have made, judged as its own, and what its containment rules out,
//! told apart. The decision is the proved `native::run::could`; view
//! renewal uses the proved `native::change::renew_observed`; what was bound
//! writable is the host's, and said here.
mod digest;

use super::*;
use crate::{roots::Roots, work::Session};
pub(super) use digest::ChangedFile;
use digest::HashBudget;
use std::path::Path;
use writfold_runtime::contain::sandbox::Folders;

/// What one command changed, sorted.
pub(super) struct Observed {
    /// Its own changes, judged.
    pub attributed: Attribution,
    /// The paths it could have changed.
    pub own: Vec<PathBuf>,
    /// Observed digests for `own` files (#1740).
    pub observed_files: Vec<ChangedFile>,
    /// True when changed files exceeded 64 files or 16 MiB (#1740).
    pub omitted_digests: bool,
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
    pub folders: &'a [PathBuf],
    pub kept: &'a [PathBuf],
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
        (cut, call, agent): (bool, CallId, AgentId),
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
        self.attributed(mounts, before, looked.beside, (cut, call, agent))
    }

    /// What the command changed in the tree, taken after the kill.
    pub(super) fn attributed(
        &self,
        at: Mounts<'_>,
        (before, cached): (&Arc<inventory::Inventory>, bool),
        beside: Vec<Before>,
        (cut, call, agent): (bool, CallId, AgentId),
    ) -> Observed {
        let after = Arc::new(inventory::take_after(at.tree, at.kb, before));
        let mut changed = inventory::changed(before, &after);
        let digests = &self.known.digests;
        let same = digests.unchanged(at.tree, (before, &after), &mut changed);
        changed.extend(at.watched.changed());
        let unseen = inventory::unseen(before, &after);
        let places: Vec<Landed> = (changed.iter())
            .map(|path| place(path, &at, (before, &after)))
            .collect();
        let (own, elsewhere): (Vec<_>, Vec<_>) = (changed.into_iter().zip(&places))
            .partition(|(_, place)| could(at.contained, at.write, **place));
        let paths =
            |half: Vec<(PathBuf, &Landed)>| half.into_iter().map(|(path, _)| path).collect();
        let (mut own, mut elsewhere): (Vec<PathBuf>, Vec<PathBuf>) = (paths(own), paths(elsewhere));
        for path in &elsewhere {
            let abs = at.tree.join(path);
            let canon = std::fs::canonicalize(&abs).unwrap_or(abs);
            self.seen.moved(&canon);
        }
        let unowned = cached && !own.is_empty();
        let mut exact = before.complete && after.complete && !cut && !unowned;
        let ran = at.ran();
        let judged = |places: &[Landed], exact| attribute(places, exact, at.write, ran);
        let mut attributed = match unowned {
            true => judged(&[], false),
            false => judged(&places, exact),
        }
        .own;
        let renew = matches!(attributed, Attribution::Changed(_) | Attribution::Beside(_));
        let mut budget = HashBudget::new();
        let mut observed_files = self.digest_and_renew(
            agent,
            at.tree,
            (before, &after),
            &own,
            (renew, false),
            &mut budget,
        );
        self.known.keep(Arc::clone(&after), self.seen.writes());
        let mut absolute: Vec<PathBuf> = own.iter().map(|path| at.tree.join(path)).collect();
        for folder in beside {
            let found = self.beside(at, folder, cut, agent, &mut budget);
            exact &= found.exact;
            attributed = worse(attributed, found.attributed);
            absolute.extend(found.own.iter().cloned());
            own.extend(found.own);
            elsewhere.extend(found.elsewhere);
            observed_files.extend(found.observed_files);
        }
        (self.seen).shell_changed(call, (at.tree, &absolute), exact);
        Observed {
            why: unknown::Why::of(before, &after, cut),
            attributed,
            own,
            observed_files,
            omitted_digests: budget.omitted,
            elsewhere,
            unseen,
            same,
            cached,
        }
    }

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

    pub(super) fn lost_note(&self, text: &mut String) {
        for folder in self.work.pending() {
            text.push_str(&format!("\nno longer a work folder: {folder}"));
        }
    }

    fn beside(
        &self,
        at: Mounts<'_>,
        (folder, before): Before,
        cut: bool,
        agent: AgentId,
        budget: &mut HashBudget,
    ) -> Beside {
        let at = Mounts {
            tree: &folder,
            ..at
        };
        let after = inventory::take_after(&folder, at.kb, &before);
        let mut changed = inventory::changed(&before, &after);
        (self.known.digests).unchanged(&folder, (&before, &after), &mut changed);
        let places: Vec<Landed> = (changed.iter())
            .map(|path| place(path, &at, (&before, &after)))
            .collect();
        let exact = before.complete && after.complete && !cut;
        let attributed = attribute(&places, exact, at.write, at.ran()).own;
        let mut own_rel = Vec::new();
        let mut elsewhere = Vec::new();
        for (path, landed) in changed.iter().zip(&places) {
            match could(at.contained, at.write, *landed) {
                true => own_rel.push(path.clone()),
                false => {
                    let abs = folder.join(path);
                    self.seen.moved(&std::fs::canonicalize(&abs).unwrap_or(abs));
                    elsewhere.push(folder.join(path));
                }
            }
        }
        let renew = matches!(attributed, Attribution::Changed(_) | Attribution::Beside(_));
        let observed_files = self.digest_and_renew(
            agent,
            &folder,
            (&before, &after),
            &own_rel,
            (renew, true),
            budget,
        );
        let own = own_rel.into_iter().map(|p| folder.join(p)).collect();
        Beside {
            attributed,
            own,
            observed_files,
            elsewhere,
            exact,
        }
    }
}

struct Beside {
    attributed: Attribution,
    own: Vec<PathBuf>,
    observed_files: Vec<ChangedFile>,
    elsewhere: Vec<PathBuf>,
    exact: bool,
}
