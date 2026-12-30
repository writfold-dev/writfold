//! Continuation off while attempts do not reconcile (#456). Core and the
//! `writfold` CLI never read this: only the agent's own calls that write,
//! run, gate, publish or spawn are refused, and reads, searches,
//! read-only `kb` verbs and `ask` keep working.
use super::CorePolicy;
use std::collections::BTreeSet;
use writfold_core::guard::Decision;
use writfold_harness::{
    event::{Event, View},
    id::{AgentId, CallId},
    site::Verdict,
    tool::{Call, Kind},
};

/// What the session's attempts keep between calls (#1542).
#[derive(Default)]
pub(crate) struct Kept {
    /// The session is in `open`, as the host last said: what one yes of
    /// the operator would let pass is said, not refused.
    pub(crate) open: bool,
    /// What holds and was said once in `open`.
    said: BTreeSet<String>,
    /// What an answer of the operator ended, and what `open` went on over,
    /// for the view; the host takes it.
    pub(crate) shown: Vec<View>,
}

/// Whether a call changes something: the calls attempts gate.
fn changes(call: &Call) -> bool {
    match call.kind {
        Kind::Write
        | Kind::Shell
        | Kind::Publish
        | Kind::Commit
        | Kind::Worktree
        | Kind::Push
        | Kind::Forward
        | Kind::Spawn
        | Kind::Deliver
        | Kind::Web => true,
        Kind::Kb => crate::tools::kb::reads::kb_changes(&call.subject),
        Kind::Read | Kind::Skill | Kind::Mail | Kind::Ask | Kind::Report => false,
    }
}

impl CorePolicy {
    /// All that stops the session now, read from Core's ledger and the
    /// journal.
    fn attempts_all(&self) -> Vec<crate::attempts::Held> {
        let Some(repo) = self.ws.repo.as_ref() else {
            return Vec::new();
        };
        let at = crate::journal::path(&repo.git_dir, &self.session);
        let read = crate::journal::read(&at).ok().flatten().unwrap_or_default();
        let now = crate::attempts::standing(&self.ws, &self.session, &read);
        match now.may_continue() {
            true => Vec::new(),
            false => now.held,
        }
    }

    /// What stops the session now: the first of it, which the way out is for.
    pub(crate) fn attempts_held(&self) -> Option<crate::attempts::Held> {
        self.attempts_all().into_iter().next()
    }

    /// The way out for a call that attempts refused: the request the
    /// operator is shown.
    pub(crate) fn attempts_way_out(
        &self,
        call: &Call,
    ) -> Option<writfold_harness::question::Question> {
        if !changes(call) {
            return None;
        }
        crate::attempts::way::question(&self.attempts_held()?)
    }

    /// Carry out the operator's choice against what holds the session now;
    /// what it ended for good is the host's to show (`attempts::way::answer`).
    pub(crate) fn attempts_settle(&mut self, about: &str, label: &str) -> String {
        if let Some(call) = crate::attempts::way::asked_call(about) {
            let (said, view) = crate::attempts::way::clear(&self.ws, &self.session, call, label);
            self.attempts.shown.extend(view);
            return said;
        }
        let Some(held) = self.attempts_held() else {
            return "nothing holds the session now".to_owned();
        };
        let (said, view) = crate::attempts::way::answer(&self.ws, &self.session, &held, label);
        self.attempts.shown.extend(view);
        said
    }

    /// `/settle` (#1555): the box for the oldest thing that holds the
    /// session or is uncertain, or the line that says there is nothing. An
    /// attempt's own call is answered by the attempt's box; what holds and
    /// names no call goes first.
    pub(crate) fn settle_asked(&self, unsure: &[(CallId, String)]) -> Event {
        let all = self.attempts_all();
        let held: BTreeSet<u64> = all.iter().filter_map(crate::attempts::Held::call).collect();
        let oldest = (unsure.iter())
            .filter(|(call, _)| !held.contains(&call.0))
            .min_by_key(|(call, _)| call.0);
        let first = all.first();
        let question = match (first, oldest) {
            (Some(first), Some((call, head))) if first.call().is_some_and(|of| call.0 < of) => {
                Some(crate::attempts::way::clear_question(*call, head))
            }
            (Some(first), _) => crate::attempts::way::question(first),
            (None, Some((call, head))) => Some(crate::attempts::way::clear_question(*call, head)),
            (None, None) => None,
        };
        match question {
            Some(question) => Event::WayOut { question },
            None => Event::Settled {
                text: "nothing holds the session, and no call is uncertain".to_owned(),
            },
        }
    }

    /// A call at a site before it runs. Attempts that do not reconcile
    /// refuse one that changes something, before any other rule is asked.
    /// In `open` they refuse nothing: every other rule is asked as ever,
    /// its no stands, and when the call goes on the host shows one line
    /// for each thing that holds, once.
    pub(super) fn pre(&mut self, agent: u32, call: &Call) -> Verdict {
        let over = match self.attempts_checked(call) {
            Ok(over) => over,
            Err(refused) => return refused,
        };
        let verdict = self.pre_sited(agent, call);
        let verdict = super::edit_read::edit_first_look(self, agent, call, verdict);
        if verdict.decision == Decision::Deny {
            return verdict;
        }
        for held in over {
            if self.attempts.said.insert(held.key()) {
                self.attempts.shown.push(View::Notice {
                    agent: AgentId(agent),
                    text: held.in_open(),
                });
            }
        }
        verdict
    }

    /// The refusal for a call that changes something while attempts do not
    /// reconcile: `not run: attempts do not reconcile: ...; next: ...`. In
    /// `open`, all that holds.
    fn attempts_checked(&self, call: &Call) -> Result<Vec<crate::attempts::Held>, Verdict> {
        if !changes(call) {
            return Ok(Vec::new());
        }
        let all = self.attempts_all();
        if self.attempts.open {
            return Ok(all);
        }
        match all.first() {
            Some(held) => {
                let (reason, next) = held.words(&self.session);
                Err(Verdict::deny(&reason, &next))
            }
            None => Ok(all),
        }
    }
}
