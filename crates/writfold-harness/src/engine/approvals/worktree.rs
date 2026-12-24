//! What the engine makes of a `worktree` call (#1294). The operator is asked
//! for every one; the yes adds the new folder as a work folder, judged by the
//! proved `native::approval::grants_work` as the box's tick is.
use super::{super::Engine, commits::said, work::why_not};
use crate::{
    event::{Command, WorkBy},
    id::AgentId,
    site::Verdict,
    standings::Reach,
    tool::{Call, Kind, Status},
};
use writfold_core::guard::Decision;
use writfold_core::native::{
    approval::{self, Answer, Mode, Standing},
    grants::Effect,
};

const AGAIN: &str = "name a new branch, a base that is here and a new folder beside the repository";

impl Engine {
    /// What the site's verdict at pre-tool becomes for a `worktree` call:
    /// `None` when it stands.
    pub(in crate::engine) fn worktree_needed(
        &self,
        call: &Call,
        verdict: &Verdict,
    ) -> Option<Verdict> {
        // A rule's refusal keeps its own words.
        if verdict.decision == Decision::Deny {
            return None;
        }
        let deny = |why: &str, fix: &str| Some(said(verdict, Decision::Deny, why, fix));
        let Some(plan) = call.commit.as_deref() else {
            return deny(
                "the worktree was not planned: its arguments could not be read",
                AGAIN,
            );
        };
        if let Some(barred) = &plan.barred {
            return deny(barred, AGAIN);
        }
        let Some(made) = &plan.made else {
            return deny("the worktree was not planned", AGAIN);
        };
        if !self.held_for(call.agent, Effect::Write).write {
            return deny("this agent may not write", "name `write` in its profile");
        }
        let off = |reach| self.standings.declared(reach) == Standing::Off;
        if off(Reach::Change) || off(Reach::Folders) {
            return deny(
                "a new worktree is turned off for this session",
                "the operator can turn it on in their own harness file",
            );
        }
        if !approval::grants_work(WorkBy::Box, Some(Answer::Session), made.place) {
            let why = format!(
                "{} could not be a work folder: {}",
                made.path,
                why_not(made.place)
            );
            return deny(&why, AGAIN);
        }
        if self.no_operator {
            return deny(
                "a new worktree needs the operator's approval and there is no operator",
                "none without an operator",
            );
        }
        match verdict.decision {
            Decision::Ask => None,
            // Open asks nothing: choosing it was the operator's yes.
            Decision::Pass | Decision::Deny if self.mode() == Mode::Open => None,
            Decision::Pass | Decision::Deny => Some(said(
                verdict,
                Decision::Ask,
                "a new worktree needs the operator's approval",
                "",
            )),
        }
    }

    /// The worktree of the call at `pos` of `agent` was made: its folder is a
    /// work folder, by the answer that made it.
    pub(in crate::engine) fn made_worktree(
        &mut self,
        agent: AgentId,
        pos: usize,
        out: &mut Vec<Command>,
    ) {
        let held = self
            .agents
            .get(&agent)
            .and_then(|state| state.calls.get(pos));
        let path = held
            .filter(|held| held.call.kind == Kind::Worktree)
            .filter(|held| {
                held.outcome
                    .as_ref()
                    .is_some_and(|done| done.status == Status::Ok)
            })
            .and_then(|held| held.call.commit.as_deref()?.made.as_ref())
            .map(|made| made.path.clone());
        if let Some(path) = path
            && self.add_work(&path)
        {
            self.tell_work(&format!("now a work folder: {path}"), out);
        }
    }
}
