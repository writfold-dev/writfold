//! The `stop`, `pre-compact` and `session-end` sites: the checkpoint draft
//! and Core's stop rules.
use super::{CorePolicy, event_input, stop_input};
use crate::refusal;
use serde_json::{Map, Value};
use writfold_harness::{engine::STOP_LIMIT, site::Verdict, turn::Ended};
use writfold_kb::{guard, guard::ledger};

impl CorePolicy {
    /// The model wants to end its turn: the checkpoint draft, then Core's
    /// stop rules, asked afresh each time, so a rule that is unmet always
    /// refuses; the engine's `STOP_LIMIT` ends the turn `Unsettled`.
    pub(super) fn stop(&mut self, agent: u32, said: Option<&str>) -> Verdict {
        let mut input = stop_input(&self.session, &self.cwd, said);
        // A child's stop is judged as the actor it is (#725); the checkpoint
        // draft is the main conversation's.
        if agent == 0 {
            if let Err(refused) = self.draft("stop", &input) {
                return refused;
            }
        } else {
            input.insert("agent_id".into(), Value::from(format!("agent-{agent}")));
            if let Some(kind) = self.children.get(&agent) {
                input.insert("agent_type".into(), Value::from(kind.as_str()));
            }
        }
        match guard::stop_told(&self.ws, &input, &self.cwd, self.now()) {
            Ok((out, rows)) => {
                let value: Value = serde_json::from_str(&out.stdout).unwrap_or(Value::Null);
                if let Some(reason) = value["reason"]
                    .as_str()
                    .filter(|_| value["decision"] == "block")
                {
                    let fix = refusal::said_next(reason)
                        .unwrap_or_else(|| "meet what the reason names, then end the turn".into());
                    let shown = refusal::bounded(&refusal::enforced(reason), STOP_LIMIT);
                    let mut verdict = Verdict::deny(&shown, &fix);
                    refusal::stopped(&rows, &self.cwd, &mut verdict);
                    return verdict;
                }
                let mut verdict = Verdict::pass();
                if let Some(text) = value["hookSpecificOutput"]["additionalContext"].as_str() {
                    verdict.injected.push(writfold_harness::site::Injection {
                        source: "stop".into(),
                        text: text.to_owned(),
                        required: false,
                    });
                }
                verdict
            }
            Err(why) => Verdict::deny(
                &format!("the stop rules could not be read: {why}; an undecided site never passes"),
                "writfold kb lint",
            ),
        }
    }

    /// Core's checkpoint draft for `event`; a draft that cannot be written
    /// refuses. A draft is never a checkpoint: `kb checkpoint` decides.
    fn draft(&self, event: &str, input: &Map<String, Value>) -> Result<(), Verdict> {
        writfold_kb::hook::draft(event, &self.ws, input, &self.cwd, self.now())
            .map(|_| ())
            .map_err(|why| {
                Verdict::deny(
                    &format!("the checkpoint draft was not written at {event}: {why}"),
                    "put the KB under Git (git init) and free its Git directory",
                )
            })
    }

    /// The context is about to be cut: the ledger's cut and the draft.
    pub(super) fn pre_compact(&mut self) -> Verdict {
        let input = event_input(
            "PreCompact",
            &self.session,
            &self.cwd,
            &[("trigger", "auto")],
        );
        if let Some(why) = ledger::cut_at_compact(&self.ws, &input, self.now()) {
            return Verdict::deny(
                &format!("the session ledger was not cut before the context cut: {why}"),
                "free the disk or fix the permissions of the KB's Git directory",
            );
        }
        match self.draft("pre-compact", &input) {
            Ok(()) => Verdict::pass(),
            Err(refused) => refused,
        }
    }

    /// The session ends: the draft records why. `how` is the main turn's
    /// end, when the host knows it.
    pub fn end(&mut self, how: Option<Ended>) -> Verdict {
        let reason = match how {
            Some(Ended::Settled) => "settled",
            Some(Ended::Unsettled) => "unsettled",
            Some(Ended::Declined) => "declined",
            Some(Ended::Held) => "held",
            Some(Ended::Interrupted) => "interrupted",
            None => "other",
        };
        let input = event_input(
            "SessionEnd",
            &self.session,
            &self.cwd,
            &[("reason", reason)],
        );
        match self.draft("session-end", &input) {
            Ok(()) => Verdict::pass(),
            Err(refused) => refused,
        }
    }
}

/// The main turn's end, as the engine's `session-end` consult words it.
pub(super) fn ended_of(said: Option<&str>) -> Option<Ended> {
    match said {
        Some("settled") => Some(Ended::Settled),
        Some("unsettled") => Some(Ended::Unsettled),
        Some("declined") => Some(Ended::Declined),
        Some("held") => Some(Ended::Held),
        Some("interrupted") => Some(Ended::Interrupted),
        _ => None,
    }
}
