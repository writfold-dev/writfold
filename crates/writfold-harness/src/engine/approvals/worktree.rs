//! What the engine makes of a `worktree` call (#1294, #1313). The operator
//! is asked for every one, and Core's `permit` says so; here are the faults
//! of its arguments. The yes adds ONLY the new folder as a work folder (never
//! the shown repository), judged by the proved `native::approval::grants_work`
//! and `native::approval::worktree_covers`.
use super::{super::Engine, commits::said, folders::components, work::why_not};
use crate::{
    event::{Command, NewTree, WorkBy},
    id::AgentId,
    site::Verdict,
    tool::{Call, Kind, Status},
};
use writfold_core::guard::Decision;
use writfold_core::native::approval::{self, Answer, Folder};

const AGAIN: &str = "name a new branch, a base that is here and a new folder beside the repository";

/// Whether approving `made` grants the new folder alone and never the
/// repository itself, via Core's proved `approval::worktree_covers` (#1313).
fn covers_only_new(engine: &Engine, made: &NewTree) -> bool {
    let repo = components(&engine.names, &made.repository);
    let new_folder = components(&engine.names, &made.path);
    let target = Folder {
        path: new_folder.clone(),
        write: true,
        secret: false,
    };
    approval::worktree_covers(
        Some(Answer::Session),
        made.place,
        &repo,
        &new_folder,
        &target,
    )
}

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
        // `worktree` with `remove: true` removes an existing clean linked worktree (#1738).
        let is_remove = call.args.contains("\"remove\":true");
        if is_remove && plan.made.is_none() {
            return match self.wants(call) {
                Ok(wants) => self.judged(call, &wants, verdict),
                Err(why) => deny(&why, "name an existing clean linked worktree to remove"),
            };
        }
        let Some(made) = &plan.made else {
            return deny("the worktree was not planned", AGAIN);
        };
        if !approval::grants_work(WorkBy::Box, Some(Answer::Session), made.place)
            || !covers_only_new(self, made)
        {
            let why = format!(
                "{} could not be a work folder: {}",
                made.path,
                why_not(made.place)
            );
            return deny(&why, AGAIN);
        }
        match self.wants(call) {
            Ok(wants) => self.judged(call, &wants, verdict),
            Err(why) => deny(&why, AGAIN),
        }
    }

    /// The worktree of the call at `pos` of `agent` was made: ONLY its new
    /// folder becomes a work folder, never the repository it was created beside.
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
        let made = held
            .filter(|held| held.call.kind == Kind::Worktree)
            .filter(|held| {
                held.outcome
                    .as_ref()
                    .is_some_and(|done| done.status == Status::Ok)
            })
            .and_then(|held| held.call.commit.as_deref()?.made.clone());
        if let Some(made) = made
            && covers_only_new(self, &made)
            && self.add_work(&made.path)
        {
            self.tell_work(&format!("now a work folder: {}", made.path), out);
        }
    }
}
