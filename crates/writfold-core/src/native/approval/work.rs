//! Work folders (#1292, `proofs/Calculus/Work.lean`,
//! `docs/rfcs/2026-12-24-approval-modes.md`): second folders treated as the
//! work tree. The host resolves and classifies each folder; which may be
//! one, who makes one and what it covers is decided here.
//!
//! Laws (each a theorem in `Calculus.Work`, linked by `*_implements`):
//! `work_never_secret`, `work_never_holds`, `work_only_by_operator`,
//! `work_cover_subset`, `work_never_kept`.
use super::{Answer, Folder, within};
use alloc::vec::Vec;

/// What the host found about a folder that is to be a work folder: a
/// second folder treated as the work tree (#1292). The root holds the work
/// tree, so it is never one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorkPlace {
    /// It is the home folder or holds it.
    pub holds_home: bool,
    /// It holds the work tree.
    pub holds_tree: bool,
    /// It is, holds or lies under a place a sign-in is kept.
    pub sign_in: bool,
    /// It is, holds or lies under a tool root: a bind of it would show what
    /// the root has covered.
    pub tool_root: bool,
    /// It is, or lies in, Git's state (`.git`, or a Git directory by any
    /// name), `.writfold/` or the KB: what no tool may write.
    pub reserved: bool,
    /// The look for repositories in it was cut short, so what they would
    /// need kept read-only is not all known.
    pub unlooked: bool,
}

/// Who says a folder is to be a work folder.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorkBy {
    /// `--work` at start.
    Flag,
    /// `/work` in the composer.
    Typed,
    /// The box of a call that named the folder to write.
    Box,
    /// A project's file.
    Project,
    /// The model's call.
    Call,
}

/// Whether a folder may be a work folder at all.
pub fn workable(place: WorkPlace) -> bool {
    if place.holds_home || place.holds_tree {
        return false;
    }
    if place.reserved || place.unlooked {
        return false;
    }
    !place.sign_in && !place.tool_root
}

/// Whether a folder becomes a work folder: only the operator makes one, by
/// the flag, the command, or the box's answer for the session.
pub fn grants_work(by: WorkBy, answer: Option<Answer>, place: WorkPlace) -> bool {
    if !workable(place) {
        return false;
    }
    match by {
        WorkBy::Flag | WorkBy::Typed => true,
        WorkBy::Box => match answer {
            Some(Answer::Session) => true,
            Some(Answer::Once | Answer::Refuse) | None => false,
        },
        WorkBy::Project | WorkBy::Call => false,
    }
}

/// Whether this folder is a work folder or lies in one.
fn in_work(granted: &[Vec<u64>], folder: &Folder) -> bool {
    let held = within(granted, &folder.path);
    if folder.secret { false } else { held }
}

/// Whether the session's work folders cover every folder a call names, for
/// reading and for writing. A call that names none is not covered.
pub fn covers_work(granted: &[Vec<u64>], asked: &[Folder]) -> bool {
    if asked.is_empty() {
        return false;
    }
    let mut all = true;
    let mut index = 0;
    while let Some(folder) = asked.get(index) {
        if !in_work(granted, folder) {
            all = false;
        }
        index = index.saturating_add(1);
    }
    all
}

/// Whether approving a `worktree` call beside `repository` with new folder
/// `new_folder` (and place `place`) covers `target` as a work folder (#1313):
/// only when `answer` grants `place`, `new_folder` is non-empty and is not
/// the repository itself or an ancestor of it, and `target` is non-secret and
/// lies under `new_folder`. The shown repository is never granted write access.
pub fn worktree_covers(
    answer: Option<Answer>,
    place: WorkPlace,
    repository: &[u64],
    new_folder: &[u64],
    target: &Folder,
) -> bool {
    if !grants_work(WorkBy::Box, answer, place) || new_folder.is_empty() || target.secret {
        return false;
    }
    if super::prefix(new_folder, repository) {
        return false;
    }
    let path: &[u64] = &target.path;
    super::prefix(new_folder, path)
}

#[cfg(test)]
mod tests;
