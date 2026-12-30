//! Kept folders (#1314, `proofs/Calculus/Kept.lean`,
//! `docs/rfcs/2026-12-24-session-friction.md`): folders kept in the
//! operator's own file for sessions started in the same tree. The host
//! resolves and classifies each folder; which may be kept, who may keep or
//! load one, and what it covers are decided here.
//!
//! Laws (each a theorem in `Calculus.Approval`, linked by `*_implements`):
//! `kept_is_session_grant`, `kept_only_in_its_tree`, `kept_never_secret`,
//! `kept_only_by_operator`.
use super::work::WorkPlace;
use super::{Answer, Folder, grantable, prefix};
use alloc::vec::Vec;

/// Who asks to keep a folder or supplies a kept one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KeptBy {
    /// The operator, at the box or in their own harness file.
    Operator,
    /// A project's harness file.
    Project,
    /// A child agent.
    Child,
    /// A sitting with no operator (`--prompt` / `--script`).
    Absent,
}

/// One kept folder entry: the canonical work tree it applies to, the
/// canonical folder path, and whether it is a work folder (`true`) or
/// read-only (`false`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KeptFolder {
    pub tree: Vec<u64>,
    pub path: Vec<u64>,
    pub write: bool,
}

/// Whether `a` and `b` are the same non-empty path, component for component.
fn same_path(a: &[u64], b: &[u64]) -> bool {
    if a.is_empty() || a.len() != b.len() {
        return false;
    }
    prefix(a, b)
}

/// Whether a folder may be kept at all: never a sign-in folder, the home
/// folder, a tree holder, or a tool root; a work folder also never a
/// reserved or unlooked place.
pub fn keepable(place: WorkPlace, write: bool) -> bool {
    if place.holds_home || place.holds_tree || place.sign_in || place.tool_root {
        return false;
    }
    if write && (place.reserved || place.unlooked) {
        return false;
    }
    true
}

/// Whether a folder may be kept when the box is answered: only by the
/// operator, only together with a session answer, and only for a keepable
/// place.
pub fn keeps_folder(by: KeptBy, answer: Option<Answer>, place: WorkPlace, write: bool) -> bool {
    if !keepable(place, write) {
        return false;
    }
    #[expect(
        clippy::match_like_matches_macro,
        reason = "plain match for Charon/Aeneas extraction"
    )]
    match (by, answer) {
        (KeptBy::Operator, Some(Answer::Session)) => true,
        _ => false,
    }
}

/// Whether a kept folder entry is active in a session started in
/// `session_tree`: only from the operator's file, only when an operator is
/// present, and only in the exact same non-empty tree.
pub fn kept_applies(by: KeptBy, present: bool, kept_tree: &[u64], session_tree: &[u64]) -> bool {
    if !present {
        return false;
    }
    match by {
        KeptBy::Operator => same_path(kept_tree, session_tree),
        KeptBy::Project | KeptBy::Child | KeptBy::Absent => false,
    }
}

/// Whether one folder in `asked` is covered by `kept`.
fn in_kept(kept: &KeptFolder, folder: &Folder) -> bool {
    if folder.secret {
        return false;
    }
    if !kept.write && !grantable(folder) {
        return false;
    }
    let kept_path: &[u64] = &kept.path;
    let folder_path: &[u64] = &folder.path;
    if kept_path.is_empty() {
        return false;
    }
    prefix(kept_path, folder_path)
}

/// Whether a kept folder covers every folder in `asked` for a session
/// started in `session_tree`: covers nothing unless `kept_applies`, and
/// otherwise covers exactly what a session answer for that folder covers
/// (read-only if `!kept.write`, work folder if `kept.write`).
pub fn covers_kept(
    by: KeptBy,
    present: bool,
    session_tree: &[u64],
    kept: &KeptFolder,
    asked: &[Folder],
) -> bool {
    if !kept_applies(by, present, &kept.tree, session_tree) || asked.is_empty() {
        return false;
    }
    let mut all = true;
    let mut index = 0;
    while let Some(folder) = asked.get(index) {
        if !in_kept(kept, folder) {
            all = false;
        }
        index = index.saturating_add(1);
    }
    all
}
