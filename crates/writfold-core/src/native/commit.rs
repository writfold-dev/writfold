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
//! - `commit_never_publishes`: no approval for commits covers a push or a post.
//! - `push_is_publish`, `push_exact`, `push_never_forced`: a push is governed
//!   only by publish standing and grant, never by commit standing or approval,
//!   never forced, and above held requires an exact push approval for its digest (#858).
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

/// The push a `push` call asks for (#858).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PushCall {
    /// Whether the named local branch exists here.
    pub branch_exists: bool,
    /// Whether the named remote is configured.
    pub remote_exists: bool,
    /// Whether force push was requested (never admitted).
    pub force: bool,
    /// Digest of the push: remote, branch, and commit tip pushed.
    pub digest: u64,
}

/// An operator answer presented for a push: tagged with which act it
/// approved, so a commit approval can never admit a push (#858).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PushAnswer {
    pub act: Act,
    pub approval: Approval,
}

/// Why a push is refused (#858).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PushRefusal {
    /// The agent does not hold the publish/push grant.
    Grant,
    /// The named local branch does not exist here.
    Branch,
    /// The named remote is not configured.
    Remote,
    /// Force push is never allowed.
    Force,
    /// A rule denied it.
    Rule,
    /// Publishing is turned off.
    Off,
    /// It would ask, and there is no operator.
    Operator,
}

/// Whether this push may be made now (#858).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PushAdmission {
    Push,
    Ask,
    Refuse(PushRefusal),
}

/// Which standing governs an act: a commit uses the commit standing; a push
/// or post uses the publish standing (#858).
fn act_standing(act: Act, commit: Standing, publish: Standing) -> Standing {
    match act {
        Act::Commit => commit,
        Act::Push | Act::Post => publish,
    }
}

/// Whether an answer admits this exact push: only a `Push` once-approval
/// whose digest equals this call's digest (remote, branch, commit tip).
/// Neither a `Commit`/`Post` approval nor any session approval admits a push.
fn push_answered(call: PushCall, answer: Option<PushAnswer>) -> bool {
    match answer {
        Some(PushAnswer {
            act: Act::Push,
            approval: Approval::Once(digest),
        }) => digest == call.digest,
        Some(PushAnswer {
            act: Act::Commit | Act::Post,
            ..
        })
        | Some(PushAnswer {
            approval: Approval::Session(_),
            ..
        })
        | None => false,
    }
}

/// What the rules and the publish standing leave open for a push.
fn push_judged(
    site: Decision,
    standing: Standing,
    call: PushCall,
    answer: Option<PushAnswer>,
    present: bool,
) -> PushAdmission {
    match (site, standing) {
        (Decision::Deny, _) => PushAdmission::Refuse(PushRefusal::Rule),
        (Decision::Pass | Decision::Ask, Standing::Off) => PushAdmission::Refuse(PushRefusal::Off),
        (Decision::Pass, Standing::Held) => PushAdmission::Push,
        (Decision::Ask, Standing::Held) | (Decision::Pass | Decision::Ask, Standing::Ask) => {
            if push_answered(call, answer) {
                PushAdmission::Push
            } else if present {
                PushAdmission::Ask
            } else {
                PushAdmission::Refuse(PushRefusal::Operator)
            }
        }
    }
}

/// Whether this exact push may be made now (#858): only with the publish
/// grant, only an existing local branch to a configured remote, never with
/// force, governed solely by `publish_standing` (never `commit_standing`),
/// and above a held standing only with an exact `Push` once-approval for
/// this call's digest.
pub fn admit_push(
    can_publish: bool,
    site: Decision,
    commit_standing: Standing,
    publish_standing: Standing,
    call: PushCall,
    answer: Option<PushAnswer>,
    present: bool,
) -> PushAdmission {
    if !can_publish {
        return PushAdmission::Refuse(PushRefusal::Grant);
    }
    if !call.branch_exists {
        return PushAdmission::Refuse(PushRefusal::Branch);
    }
    if !call.remote_exists {
        return PushAdmission::Refuse(PushRefusal::Remote);
    }
    if call.force {
        return PushAdmission::Refuse(PushRefusal::Force);
    }
    let standing = act_standing(Act::Push, commit_standing, publish_standing);
    push_judged(site, standing, call, answer, present)
}

#[cfg(test)]
mod tests;
