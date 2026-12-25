//! Continuation off while attempts do not reconcile (#456). Core and the
//! `writfold` CLI never read this: only the agent's own calls that write,
//! run, gate, publish or spawn are refused, and reads, searches,
//! read-only `kb` verbs and `ask` keep working.
use super::CorePolicy;
use writfold_harness::{site::Verdict, tool::Call, tool::Kind};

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
    /// What stops the session now, read from Core's ledger and the journal.
    pub(crate) fn attempts_held(&self) -> Option<crate::attempts::Held> {
        let git_dir = &self.ws.repo.as_ref()?.git_dir;
        let at = crate::journal::path(git_dir, &self.session);
        let read = crate::journal::read(&at).ok().flatten().unwrap_or_default();
        let now = crate::attempts::standing(&self.ws, &self.session, &read);
        if now.may_continue() {
            return None;
        }
        now.held.into_iter().next()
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

    /// Carry out the operator's choice against what holds the session now.
    pub(crate) fn attempts_settle(&self, label: &str) -> String {
        match self.attempts_held() {
            Some(held) => crate::attempts::way::settle(&self.ws, &self.session, &held, label),
            None => "nothing holds the session now".to_owned(),
        }
    }

    /// The refusal for a call that changes something while attempts do not
    /// reconcile: `not run: attempts do not reconcile: ...; next: ...`.
    pub(super) fn attempts_checked(&self, call: &Call) -> Verdict {
        if !changes(call) {
            return Verdict::pass();
        }
        match self.attempts_held() {
            None => Verdict::pass(),
            Some(held) => {
                let (reason, next) = held.words();
                Verdict::deny(&reason, &next)
            }
        }
    }
}
