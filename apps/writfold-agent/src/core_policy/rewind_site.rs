//! A turn's mark and a rewind (#1193): the ledger's line first, then what
//! the policy holds of the conversation that left.
use super::CorePolicy;
use writfold_harness::id::AgentId;
use writfold_kb::guard::{ledger, ledger_turns};

/// Who wrote a mark or a rewind.
const VIA: &str = "writfold-agent";

fn actor(agent: AgentId) -> String {
    match agent {
        AgentId::MAIN => "main".to_owned(),
        AgentId(n) => format!("agent-{n}"),
    }
}

impl CorePolicy {
    /// A turn opens with the agent's `at`-th prompt.
    pub(super) fn mark_turn(&mut self, agent: AgentId, at: usize) {
        self.opened.insert(
            at,
            self.required.iter().map(|row| row.source.clone()).collect(),
        );
        let who = actor(agent);
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a turn with no mark makes a rewind take back more"
        )]
        let _ = ledger_turns::mark(
            &self.ws,
            (&self.session, &who),
            at as u64,
            &self.cwd,
            (self.now(), VIA),
        );
    }

    /// The operator goes back to before the `passed`-th prompt. An error
    /// has changed nothing, in the ledger or here.
    pub(super) fn take_back(&mut self, agent: AgentId, passed: usize) -> Result<(), String> {
        let who = actor(agent);
        ledger_turns::rewind(
            &self.ws,
            (&self.session, &who),
            passed as u64,
            (self.now(), VIA),
        )
        .map_err(|why| {
            let file = ledger::path(&self.ws, &self.session)
                .map_or_else(String::new, |p| p.display().to_string());
            format!("{why}\nnext: make {file} writable, then rewind again")
        })?;
        self.satisfied.clear();
        self.seen.forget();
        self.held.clear();
        // A skill loaded in a turn that left is not put back after a cut:
        // it is owed again when a rule asks.
        let before = self.opened.remove(&passed).unwrap_or_default();
        self.opened.retain(|at, _| *at < passed);
        self.required
            .retain(|row| !row.source.starts_with("skill:") || before.contains(&row.source));
        // The instructions stay in front of the conversation.
        if agent == AgentId::MAIN {
            self.credit_given(0);
        }
        Ok(())
    }
}
