//! What the engine makes of a `commit` call (#853): the proved
//! `native::commit::admit` over what the host planned, and the session
//! approval of commits on one branch.
use super::super::Engine;
use crate::wants::numbers;
use crate::{
    event::{Command, Granted},
    site::Verdict,
    tool::{Call, Kind},
    wants::{Act, Want},
};
use writfold_core::guard::Decision;
use writfold_core::native::{
    approval::Standing,
    commit::{self, Admission, Fresh, Refusal},
    grants::Effect,
};

/// A session approval of commits on one branch. Held in memory only, and
/// gone after a resume, as one by words is.
#[derive(Debug)]
pub(crate) struct Branch {
    pub id: u64,
    /// The work folder it is for; `None` for the work tree (#1293). A
    /// branch of one repository is not the branch of another.
    pub folder: Option<String>,
    pub name: String,
    pub digest: String,
}

impl Branch {
    pub(super) fn row(&self) -> Granted {
        Granted {
            id: self.id,
            once: false,
            reach: "commits".to_owned(),
            words: match &self.folder {
                Some(folder) => format!("on {} in {folder}", self.name),
                None => format!("on {}", self.name),
            },
            digest: self.digest.clone(),
        }
    }
}

/// A name as the proved kernel reads it: a number that is the same for the
/// same name and for no other.
fn named(name: &str) -> u64 {
    numbers(&[name.to_owned()]).first().copied().unwrap_or(0)
}

/// A branch of one repository, as one number.
fn on(folder: Option<&str>, branch: &str) -> u64 {
    named(&format!("{}\0{branch}", folder.unwrap_or_default()))
}

/// The site's verdict with another decision and its words.
pub(super) fn said(of: &Verdict, decision: Decision, reason: &str, fix: &str) -> Verdict {
    let mut verdict = Verdict::deny(reason, fix);
    verdict.decision = decision.into();
    verdict.injected = of.injected.clone();
    if fix.is_empty() {
        verdict.fix = None;
    }
    verdict
}

/// The words of a refusal and its next step.
fn why(refusal: Refusal) -> (&'static str, &'static str) {
    match refusal {
        Refusal::Grant => (
            "this agent may not commit",
            "name `write` and `commit` in its profile",
        ),
        Refusal::Empty => ("no path is named", "name the files to commit in `paths`"),
        Refusal::Reserved => (
            "a path is in .git, .writfold/ or the KB, which the commit tool never commits",
            "name the files to commit, not a folder that holds these",
        ),
        Refusal::Outside => (
            "a path is outside the work tree",
            "name paths of the work tree",
        ),
        Refusal::Missing => (
            "a path is neither on disk nor tracked",
            "name files that exist, or ones that were deleted",
        ),
        Refusal::Name => (
            "the new branch's name is not one Git takes",
            "choose another name",
        ),
        Refusal::Exists => (
            "the new branch exists already",
            "leave `branch` out to commit where you are, or choose a new name",
        ),
        Refusal::Rule => ("a rule denies it", "meet what the rule names"),
        Refusal::Off => (
            "committing is turned off for this session",
            "do without it; the operator can turn it on in their own harness file",
        ),
        Refusal::Operator => (
            "committing needs the operator's approval and there is no operator",
            "none without an operator",
        ),
    }
}

impl Engine {
    /// What the site's verdict at pre-tool becomes for a `commit` call:
    /// `None` when it stands.
    pub(in crate::engine) fn commit_needed(
        &self,
        call: &Call,
        verdict: &Verdict,
    ) -> Option<Verdict> {
        // A rule's refusal keeps its own words.
        if verdict.decision == Decision::Deny {
            return None;
        }
        let Some(plan) = call.commit.as_deref() else {
            return Some(said(
                verdict,
                Decision::Deny,
                "the commit was not planned: its arguments could not be read",
                "give `message`, `paths` and at most `branch`",
            ));
        };
        if let Some(barred) = &plan.barred {
            return Some(said(
                verdict,
                Decision::Deny,
                barred,
                "commit from your own shell",
            ));
        }
        let mut held = self.held_for(call.agent, Effect::Commit);
        held.write = self.held_for(call.agent, Effect::Write).write;
        let asked = commit::Call {
            fresh: (plan.fresh).map(|(well_formed, exists)| Fresh {
                well_formed,
                exists,
            }),
            branch: None,
            digest: named(&self.digest.of(call)),
        };
        // Only the faults of the call itself are refused here: who may
        // commit is `permit`'s, as for every call.
        match commit::admit(
            held,
            verdict.decision.word(),
            Standing::Held,
            &plan.places,
            asked,
            None,
            !self.no_operator,
        ) {
            Admission::Commit | Admission::Ask => None,
            Admission::Refuse(refusal) => {
                let (reason, fix) = why(refusal);
                Some(said(verdict, Decision::Deny, reason, fix))
            }
        }
    }

    /// Whether a box about `call` may offer its branch: nobody but the mode
    /// speaks of committing, which in `auto` asks once a branch (#1297).
    pub(in crate::engine) fn branch_offered(&self, call: &Call) -> bool {
        let Some(wants) = self.wants(call).ok().filter(|_| !self.ruled(call)) else {
            return false;
        };
        let id = call.id.0;
        let commits = |want: &&Want| want.act == Act::Commit;
        let mut own = wants.must.iter().filter(commits).peekable();
        own.peek().is_some() && own.all(|want| self.unsaid(call, &want.effect(id)))
    }

    /// Whether a session approval covers the branch this call commits on. A
    /// call that makes a branch is never covered: the branch named was
    /// another.
    pub(in crate::engine) fn branch_covered(&self, call: &Call) -> bool {
        let Some(plan) = call.commit.as_deref().filter(|plan| plan.fresh.is_none()) else {
            return false;
        };
        let folder = plan.folder.as_deref();
        let branch = plan.branch.as_deref().map(|name| on(folder, name));
        self.approvals_count()
            && (self.commits.iter())
                .any(|held| Some(on(held.folder.as_deref(), &held.name)) == branch)
    }

    /// The operator said yes to commits on this call's branch.
    pub(in crate::engine) fn remember_branch(&mut self, call: &Call, out: &mut Vec<Command>) {
        if call.kind != Kind::Commit || !self.branch_offered(call) {
            return;
        }
        let planned = call.commit.as_ref();
        let Some((folder, name)) =
            planned.and_then(|plan| Some((plan.folder.clone(), plan.branch.clone()?)))
        else {
            return;
        };
        self.next_approval = self.next_approval.saturating_add(1);
        self.commits.push(Branch {
            id: self.next_approval,
            folder,
            name,
            digest: self.digest.of(call),
        });
        self.show_approvals(out);
    }
}
