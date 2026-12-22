//! The session's own two sites (#467, #466): `session-start`, asked once
//! before the first prompt, injects Core's start packet and opens the
//! ledger; `session-end`, asked once when the session closes, writes the
//! checkpoint draft with the way the main turn ended. They are outside any
//! turn: neither moves the turn kernel, and `session-end` cannot block.
use super::Engine;
use crate::{
    event::{Command, ModelChoice, View},
    id::{AgentId, Consult},
    site::{Site, Verdict},
    turn::Ended,
};
use writfold_core::guard::Decision;

/// The word the end's site is told: how the main turn ended.
pub fn reason(how: Option<Ended>) -> &'static str {
    match how {
        Some(Ended::Settled) => "settled",
        Some(Ended::Unsettled) => "unsettled",
        Some(Ended::Declined) => "declined",
        Some(Ended::Held) => "held",
        Some(Ended::Interrupted) => "interrupted",
        None => "other",
    }
}

impl Engine {
    /// The operator chose the model: the adapter is told, and the screen.
    pub(super) fn use_model(choice: ModelChoice, out: &mut Vec<Command>) {
        out.push(Command::Use(choice.clone()));
        out.push(Command::Show(View::Model(choice)));
    }

    /// Ask a session site. The answer is [`Event::Verdict`] naming this
    /// consult; one that does not come by the deadline is undecided.
    pub(crate) fn session_site(
        &mut self,
        site: Site,
        said: Option<String>,
        out: &mut Vec<Command>,
    ) {
        let consult = self.fresh();
        let deadline_ms = self.now_ms().saturating_add(site.deadline_ms());
        self.sessions.insert(consult, (site, deadline_ms));
        out.push(Command::Consult {
            agent: AgentId::MAIN,
            site,
            consult,
            call: None,
            outcome: None,
            said,
            deadline_ms,
        });
    }

    /// The edge opens the session.
    pub(crate) fn session_start(&mut self, out: &mut Vec<Command>) {
        self.session_site(Site::SessionStart, None, out);
    }

    /// The edge closes the session, with how the main turn ended.
    pub(crate) fn session_end(&mut self, how: Option<Ended>, out: &mut Vec<Command>) {
        self.session_site(Site::SessionEnd, Some(reason(how).to_owned()), out);
    }

    /// A session site answered: its injections go before the next request
    /// and a refusal is shown. `false` when `consult` is not one of theirs.
    pub(crate) fn session_verdict(
        &mut self,
        site: Site,
        consult: Consult,
        verdict: &Verdict,
        out: &mut Vec<Command>,
    ) -> bool {
        if self.sessions.get(&consult).map(|(asked, _)| *asked) != Some(site) {
            return false;
        }
        self.sessions.remove(&consult);
        self.inject(AgentId::MAIN, verdict, out);
        if verdict.decision != Decision::Pass {
            self.show_refused(site, verdict, out);
        }
        true
    }

    fn show_refused(&self, site: Site, verdict: &Verdict, out: &mut Vec<Command>) {
        out.push(Command::Show(View::Refused {
            agent: AgentId::MAIN,
            call: None,
            site,
            reason: verdict.reason.clone(),
            fix: verdict.fix.clone(),
            head: None,
            parts: None,
        }));
    }

    /// Session sites past their deadline are undecided: refused, shown.
    pub(crate) fn expire_sessions(&mut self, out: &mut Vec<Command>) {
        let late: Vec<(Consult, Site)> = self
            .sessions
            .iter()
            .filter(|(_, (_, at))| *at <= self.now_ms())
            .map(|(consult, (site, _))| (*consult, *site))
            .collect();
        for (consult, site) in late {
            self.sessions.remove(&consult);
            self.show_refused(site, &Verdict::expired(site), out);
        }
    }
}
