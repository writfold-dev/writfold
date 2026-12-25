//! Continuation off while attempts do not reconcile (#456). Core and the
//! `writfold` CLI never read this: only the agent's own calls that write,
//! run, gate, publish or spawn are refused, and reads, searches,
//! read-only `kb` verbs and `ask` keep working.
use super::CorePolicy;
use std::collections::BTreeSet;
use writfold_core::guard::Decision;
use writfold_harness::{event::View, id::AgentId, site::Verdict, tool::Call, tool::Kind};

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

/// Whether a `kb` line's verb writes, in the words the tool would run: a
/// quoted verb is the verb. A line that does not split runs nothing.
pub(crate) fn kb_changes(line: &str) -> bool {
    let words = crate::tools::kb::words(line).unwrap_or_default();
    let mut words = words.iter().map(String::as_str);
    match (words.next(), words.next()) {
        (Some("gate" | "plan"), Some("status" | "next")) => false,
        (Some("gate" | "plan" | "checkpoint"), _) => true,
        _ => false,
    }
}

/// Whether a call changes something: the calls attempts gate.
fn changes(call: &Call) -> bool {
    match call.kind {
        Kind::Write
        | Kind::Shell
        | Kind::Publish
        | Kind::Commit
        | Kind::Worktree
        | Kind::Spawn
        | Kind::Deliver
        | Kind::Web => true,
        Kind::Kb => kb_changes(&call.subject),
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
    pub(crate) fn attempts_settle(&mut self, label: &str) -> String {
        let Some(held) = self.attempts_held() else {
            return "nothing holds the session now".to_owned();
        };
        let (said, view) = crate::attempts::way::answer(&self.ws, &self.session, &held, label);
        self.attempts.shown.extend(view);
        said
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
