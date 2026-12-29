//! The goal at the sites (#1600): one more requirement on the main agent's
//! stop, asked after Core's rules have passed, so it turns a pass into a
//! refusal and never the other way. A child's stop owes no goal. The note
//! rides each prompt, and only the main agent claims an open one.
use super::CorePolicy;
use writfold_core::guard::Decision;
use writfold_harness::{
    site::{Injection, Parts, Verdict},
    tool::Call,
};
use writfold_harness_view::goal::{NOTE, REFUSAL, TOO};
use writfold_kb::plan::goal_line::{self, Place};

/// What the plan's line is beside a goal in words or with a command.
const DATA: &str = "the run's plan, not this goal's check";

impl CorePolicy {
    /// A claim with no goal to claim, or by a child, never reaches the
    /// operator.
    pub(super) fn claim_refused(&self, agent: u32, call: &Call) -> Option<Verdict> {
        if !crate::goal::claims(call) {
            return None;
        }
        if agent != 0 {
            return Some(Verdict::deny(
                "only the main agent says that the session's goal is reached",
                "report to your parent what you found",
            ));
        }
        if self.goal.open().is_none() {
            return Some(Verdict::deny(
                "no goal is open: there is nothing to claim",
                "end your turn with your answer, or ask without \"goal\"",
            ));
        }
        if let Err(why) = self.goal.plan_claim_check(&self.ws, &self.cwd, self.now()) {
            return Some(Verdict::deny(
                &why,
                "finish the open plan steps before claiming the goal",
            ));
        }
        None
    }

    /// What Core let through, unless the goal is still open.
    pub(super) fn goal_owed(&mut self, agent: u32, mut verdict: Verdict) -> Verdict {
        let waiting = self.tasks_mgr.has_running_marked_main();
        let Some(owed) = (agent == 0)
            .then(|| {
                self.goal
                    .at_stop_in(&self.ws, &self.cwd, self.now(), waiting)
            })
            .flatten()
        else {
            return verdict;
        };
        verdict.decision = Decision::Deny.into();
        verdict.reason = format!("the goal is open: {}", owed.words);
        verdict.fix = Some(owed.ways);
        if let Some(Place { line, next }) = self.plan_place() {
            verdict.reason = format!("{}\n{line} ({DATA})", verdict.reason);
            if let Some((fix, next)) = verdict.fix.as_mut().zip(next) {
                fix.push_str(&format!("; the plan's next: {next}"));
            }
        }
        // It names no obligation, so no earlier turn's end carries it (#916).
        verdict.parts = Some(Box::new(Parts {
            rule: Some(REFUSAL.to_owned()),
            owes: Some(owed.why),
            ..Parts::default()
        }));
        verdict
    }

    /// A rule's refusal with a goal open names it too, as one more part that
    /// no earlier turn ended owing: the turn goes on.
    pub(super) fn goal_too(&self, agent: u32, verdict: &mut Verdict) {
        let Some(stated) = self.goal.open().filter(|_| agent == 0) else {
            return;
        };
        verdict.reason = format!("{}\n{TOO}{}", verdict.reason, stated.shown());
        if let Some(parts) = verdict.parts.as_mut() {
            parts.brought.push(None);
        }
    }

    /// The main agent's prompt while a goal is open carries its note.
    pub(super) fn prompt_noted(&mut self, agent: u32, said: Option<&str>) -> Verdict {
        let verdict = self.prompt_site(said);
        self.goal_noted(agent, verdict)
    }

    /// The main agent's prompt while a goal is open carries its note.
    pub(super) fn goal_noted(&mut self, agent: u32, mut verdict: Verdict) -> Verdict {
        if agent == 0
            && let Some(row) = self.goal_row()
        {
            self.goal.prompted();
            verdict.injected.push(row);
        }
        verdict
    }

    /// The note of the goal that is open now. A context cut puts it back,
    /// and nothing of a goal that has ended.
    pub(super) fn goal_row(&self) -> Option<Injection> {
        let mut text = self.goal.note()?;
        if let Some(Place { line, .. }) = self.plan_place() {
            text.push_str(&format!("\n{line} ({DATA})"));
        }
        Some(Injection {
            source: NOTE.to_owned(),
            text,
            required: true,
        })
    }

    /// Where the run's plan stands now, from its files.
    fn plan_place(&self) -> Option<Place> {
        goal_line::read(&self.ws, &self.cwd, None, self.now())
    }
}
