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
        self.goal.open().is_none().then(|| {
            Verdict::deny(
                "no goal is open: there is nothing to claim",
                "end your turn with your answer, or ask without \"goal\"",
            )
        })
    }

    /// What Core let through, unless the goal is still open.
    pub(super) fn goal_owed(&mut self, agent: u32, mut verdict: Verdict) -> Verdict {
        let Some(owed) = (agent == 0).then(|| self.goal.at_stop()).flatten() else {
            return verdict;
        };
        verdict.decision = Decision::Deny.into();
        verdict.reason = format!("the goal is open: {}", owed.words);
        verdict.fix = Some(owed.ways);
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
        self.goal.note().map(|text| Injection {
            source: NOTE.to_owned(),
            text,
            required: true,
        })
    }
}
