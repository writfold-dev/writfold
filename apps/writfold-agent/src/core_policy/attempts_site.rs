//! Continuation off while attempts do not reconcile (#456). Core and the
//! `writfold` CLI never read this: only the agent's own calls that write,
//! run, gate, publish or spawn are refused, and reads, searches,
//! read-only `kb` verbs and `ask` keep working.
use super::CorePolicy;
use std::collections::BTreeSet;
use writfold_core::guard::Decision;
use writfold_harness::{event::View, site::Verdict, tool::Call, tool::Kind};

/// What the session's attempts keep between calls (#1542).
#[derive(Default)]
pub(crate) struct Kept {
    /// The session is in `open`, as the host last said: what one yes of
    /// the operator would let pass is said, not refused.
    pub(crate) open: bool,
    /// What holds and was said once in `open`.
    said: BTreeSet<String>,
    /// What an answer of the operator ended, for the view; the host takes it.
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
    /// operator is shown. None in `open`, where nothing was refused and no
    /// box is drawn.
    pub(crate) fn attempts_way_out(
        &self,
        call: &Call,
    ) -> Option<writfold_harness::question::Question> {
        if !changes(call) || self.attempts.open {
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

    /// The refusal for a call that changes something while attempts do not
    /// reconcile: `not run: attempts do not reconcile: ...; next: ...`. In
    /// `open` it is no refusal: the site asks once for what holds, which
    /// the engine lets through with a line that says so, and passes after.
    pub(super) fn attempts_checked(&mut self, call: &Call) -> Verdict {
        if !changes(call) {
            return Verdict::pass();
        }
        let Some(held) = self.attempts_held() else {
            return Verdict::pass();
        };
        let (reason, next) = held.words(&self.session);
        if !self.attempts.open {
            return Verdict::deny(&reason, &next);
        }
        if !self.attempts.said.insert(held.key()) {
            return Verdict::pass();
        }
        Verdict {
            decision: Decision::Ask,
            ..Verdict::deny(&reason, &next)
        }
    }
}
