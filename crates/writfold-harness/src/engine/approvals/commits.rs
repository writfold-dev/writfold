//! What the engine makes of a `commit` call (#853): the proved
//! `native::commit::admit` over what the host planned, and the session
//! approval of commits on one branch.
use super::super::{Engine, ask::numbers};
use crate::{
    event::{Command, Granted},
    site::Verdict,
    standings::Reach,
    tool::{Call, Kind},
};
use writfold_core::guard::Decision;
use writfold_core::native::{
    commit::{self, Admission, Approval, Fresh, Refusal},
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
fn said(of: &Verdict, decision: Decision, reason: &str, fix: &str) -> Verdict {
    let mut verdict = Verdict::deny(reason, fix);
    verdict.decision = decision;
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
        let folder = plan.folder.as_deref();
        let branch = plan.branch.as_deref().map(|name| on(folder, name));
        let approval = (self.commits.iter())
            .map(|held| on(held.folder.as_deref(), &held.name))
            .find(|held| Some(*held) == branch)
            .map(Approval::Session);
        let asked = commit::Call {
            fresh: (plan.fresh).map(|(well_formed, exists)| Fresh {
                well_formed,
                exists,
            }),
            branch,
            digest: named(&self.digest.of(call)),
        };
        let admitted = commit::admit(
            held,
            verdict.decision,
            self.stands(Reach::Commit),
            &plan.places,
            asked,
            approval,
            !self.no_operator,
        );
        match admitted {
            Admission::Commit => None,
            Admission::Ask if verdict.decision == Decision::Ask => None,
            Admission::Ask => Some(said(
                verdict,
                Decision::Ask,
                "committing needs the operator's approval",
                "",
            )),
            Admission::Refuse(Refusal::Off)
                if let Some(by) = self.standings.turned_off_by(Reach::Commit) =>
            {
                let reason = format!("{by} turns off committing");
                let fix = "do without it; only that file can turn it on";
                Some(said(verdict, Decision::Deny, &reason, fix))
            }
            Admission::Refuse(refusal) => {
                let (reason, fix) = why(refusal);
                Some(said(verdict, Decision::Deny, reason, fix))
            }
        }
    }

    /// The operator said yes to commits on this call's branch.
    pub(in crate::engine) fn remember_branch(&mut self, call: &Call, out: &mut Vec<Command>) {
        if call.kind != Kind::Commit {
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
