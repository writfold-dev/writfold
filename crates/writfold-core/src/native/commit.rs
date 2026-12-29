//! What a commit made by the host may do (#852, `proofs/Calculus/Commit.lean`,
//! `docs/rfcs/2026-12-22-commit-from-the-session.md`). A session cannot write
//! under `.git`: the model names the paths and writes the message, and the
//! host makes the commit. Nothing here is wired yet. The host classifies
//! each path, reads the branch, and names a branch or a digest by a number
//! that is the same for the same one and for no other; the Git commands are
//! the host's too (tested).
//!
//! Laws (each a theorem in `Calculus.Commit`, linked by `*_implements`):
//! - `commit_needs_write`, `commit_needs_grant`: no commit without both the
//!   write and the commit grant.
//! - `commit_within_tree`: an admitted commit names at least one path, and
//!   only paths inside the work tree, none reserved.
//! - `commit_exactly_approved`: unless the site passed and commits are held,
//!   a commit needs an answer: one that names this call's digest, or, when
//!   no rule asked, a session approval for this branch.
//! - `session_commit_same_branch`: a session approval admits only on the
//!   branch it was given for, and never answers a rule.
//! - `new_branch_only`: a new branch is well named and does not exist.
//! - `commit_deny_stays`, `commit_off_stays`: no answer lifts either.
//! - `commit_no_operator_never_asks`, `asked_then_admitted`: a box is raised
//!   only with an operator present, and only for a commit that a yes admits.
//! - `project_never_admits_more`: a project file never adds a commit.
//! - `commit_never_publishes`: the standing for commits says nothing of a
//!   push or a post, and no approval for commits covers one.
use super::approval::Standing;
use crate::guard::Decision;

/// Something Git or a route does with the operator's work.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Act {
    /// One commit in this repository.
    Commit,
    /// Commits sent to a remote.
    Push,
    /// Text posted through a route.
    Post,
}

/// Where a named path lies, as the host classified it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Place {
    /// Inside the work tree and not reserved.
    Inside,
    /// `.git`, `.writfold/` or the KB.
    Reserved,
    /// Outside the work tree.
    Outside,
    /// Neither on disk nor tracked, so there is nothing to commit.
    Missing,
}

/// The new branch a call asks for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Fresh {
    pub well_formed: bool,
    pub exists: bool,
}

/// The commit a call asks for, apart from its paths.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Call {
    /// The new branch it asks for, if any.
    pub fresh: Option<Fresh>,
    /// The branch the commit lands on; `None` on a detached `HEAD`.
    pub branch: Option<u64>,
    /// The digest of the message, the paths, the branch and the parent.
    pub digest: u64,
}

/// The operator's answer the host holds for a call.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Approval {
    /// Yes to the commit with this digest.
    Once(u64),
    /// Yes to commits on this branch for the session.
    Session(u64),
}

/// Why a commit is refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    /// The agent does not hold the write and the commit grant.
    Grant,
    /// No path is named.
    Empty,
    Reserved,
    Outside,
    Missing,
    /// The new branch's name is not one Git takes.
    Name,
    /// The new branch exists already.
    Exists,
    /// A rule denied it.
    Rule,
    /// Commits are turned off.
    Off,
    /// It would ask, and there is no operator.
    Operator,
}

/// Whether this commit may be made now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Admission {
    Commit,
    Ask,
    Refuse(Refusal),
}

/// The standing that governs an act: `commit`'s for a commit, `publish`'s
/// for whatever leaves the machine.
pub fn governing(act: Act, commit: Standing, publish: Standing) -> Standing {
    match act {
        Act::Commit => commit,
        Act::Push | Act::Post => publish,
    }
}

/// Whether a session approval for commits on the branch `held` covers an
/// act on `branch`: a commit on that same branch, and nothing else.
pub fn covers(held: u64, act: Act, branch: Option<u64>) -> bool {
    match (act, branch) {
        (Act::Commit, Some(on)) => held == on,
        (Act::Commit, None) | (Act::Push | Act::Post, _) => false,
    }
}

/// The first path a commit may not name, or that it names none.
fn paths_flaw(paths: &[Place]) -> Option<Refusal> {
    if paths.is_empty() {
        return Some(Refusal::Empty);
    }
    let mut index = 0;
    while index < paths.len() {
        match paths[index] {
            Place::Inside => {}
            Place::Reserved => return Some(Refusal::Reserved),
            Place::Outside => return Some(Refusal::Outside),
            Place::Missing => return Some(Refusal::Missing),
        }
        index += 1;
    }
    None
}

/// What is wrong with the new branch a call asks for.
fn branch_flaw(fresh: Option<Fresh>) -> Option<Refusal> {
    match fresh {
        None => None,
        Some(new) => {
            if !new.well_formed {
                Some(Refusal::Name)
            } else if new.exists {
                Some(Refusal::Exists)
            } else {
                None
            }
        }
    }
}

/// Whether an answer admits this call. A session approval answers for the
/// effect only: when a rule asked (`site` is not a pass), the answer has to
/// name this very commit.
fn answered(site: Decision, call: Call, approval: Option<Approval>) -> bool {
    match approval {
        None => false,
        Some(Approval::Once(digest)) => digest == call.digest,
        Some(Approval::Session(held)) => match site {
            Decision::Pass => covers(held, Act::Commit, call.branch),
            Decision::Ask | Decision::Deny => false,
        },
    }
}

/// What the rules and the standing leave open, once the call is in bounds.
fn judged(
    site: Decision,
    standing: Standing,
    call: Call,
    approval: Option<Approval>,
    present: bool,
) -> Admission {
    match (site, standing) {
        (Decision::Deny, _) => Admission::Refuse(Refusal::Rule),
        (Decision::Pass | Decision::Ask, Standing::Off) => Admission::Refuse(Refusal::Off),
        (Decision::Pass, Standing::Held) => Admission::Commit,
        (Decision::Ask, Standing::Held) | (Decision::Pass | Decision::Ask, Standing::Ask) => {
            if answered(site, call, approval) {
                Admission::Commit
            } else if present {
                Admission::Ask
            } else {
                Admission::Refuse(Refusal::Operator)
            }
        }
    }
}

/// Whether this exact commit may be made now. `standing` is the effective
/// one: the project file's met with the operator's, in the mode in force.
#[expect(
    clippy::too_many_arguments,
    reason = "pure Aeneas kernel taking flat boolean grants after Grants removal (#1353)"
)]
pub fn admit(
    can_write: bool,
    can_commit: bool,
    site: Decision,
    standing: Standing,
    paths: &[Place],
    call: Call,
    approval: Option<Approval>,
    present: bool,
) -> Admission {
    if !can_write || !can_commit {
        return Admission::Refuse(Refusal::Grant);
    }
    if let Some(why) = paths_flaw(paths) {
        return Admission::Refuse(why);
    }
    if let Some(why) = branch_flaw(call.fresh) {
        return Admission::Refuse(why);
    }
    judged(site, standing, call, approval, present)
}

#[cfg(test)]
mod tests;
