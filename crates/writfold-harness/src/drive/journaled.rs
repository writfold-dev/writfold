//! What the driver does for the journal and the policy when the engine
//! releases a call, ends a child or loads a skill for one (#527, #531).
use super::{Driver, Ports};
use crate::event::{Event, View};

impl Driver {
    /// A call was released: its line is written, or kept here with no journal.
    pub(super) fn released(
        &mut self,
        release: crate::engine::report::Release,
        ports: &mut Ports<'_>,
        shown: &mut Vec<View>,
    ) {
        match ports.journal.as_deref_mut() {
            Some(journal) => {
                if let Err(why) = journal.released(&release) {
                    shown.push(View::Notice {
                        agent: release.agent,
                        text: format!("the session journal is incomplete: {why}"),
                    });
                }
            }
            None => self.unjournaled.push(release),
        }
    }

    /// A request is to be made: what it gives the model is written first.
    pub(super) fn request(
        &mut self,
        agent: crate::id::AgentId,
        released: Vec<crate::event::Released>,
        ports: &mut Ports<'_>,
        shown: &mut Vec<View>,
    ) {
        if let Some(journal) = ports.journal.as_deref_mut()
            && let Err(why) = journal.given(agent, &released)
        {
            let text = format!("the session journal is incomplete: {why}");
            shown.push(View::Notice { agent, text });
        }
        self.flights.ask(agent, released);
    }

    /// A skill was put in a child's context: the policy records it as the
    /// child's own load.
    pub(super) fn loaded(
        &mut self,
        agent: crate::id::AgentId,
        skill: &str,
        ports: &mut Ports<'_>,
        shown: &mut Vec<View>,
    ) {
        if let Err(why) = ports.policy.loaded(agent, skill) {
            shown.push(View::Notice {
                agent,
                text: format!("the load of skill {skill} could not be recorded: {why}"),
            });
        }
    }

    /// Stage unsent rows before a mid-turn cut, weigh the conversation, and
    /// feed the result back as [`Event::Weighed`] (#1588).
    pub(super) fn weigh(
        &mut self,
        agent: crate::id::AgentId,
        released: Vec<crate::event::Released>,
        ports: &mut Ports<'_>,
        shown: &mut Vec<View>,
    ) {
        if !released.is_empty() {
            if let Some(journal) = ports.journal.as_deref_mut()
                && let Err(why) = journal.given(agent, &released)
            {
                let text = format!("the session journal is incomplete: {why}");
                shown.push(View::Notice { agent, text });
            }
            ports.model.stage(agent, &released);
        }
        let weight = ports.model.weigh(agent);
        self.push(Event::Weighed { agent, weight });
    }

    /// A child ended: what the released lines say of it goes back as an event.
    pub(super) fn count(&mut self, agent: crate::id::AgentId, ports: &Ports<'_>) {
        let tally = match ports.journal.as_deref() {
            Some(journal) => journal.counts(agent),
            None => crate::engine::report::fold(&self.unjournaled, agent),
        };
        self.push(Event::Counted { agent, tally });
    }
}

pub(super) fn record_mail_fate(
    id: &str,
    fate: crate::event::MailFate,
    reason: Option<&str>,
    ports: &mut Ports<'_>,
    shown: &mut Vec<View>,
) {
    if let Some(journal) = ports.journal.as_deref_mut()
        && let Err(why) = journal.mail_fate(id, fate, reason)
    {
        shown.push(View::Notice {
            agent: crate::id::AgentId::MAIN,
            text: format!("the session journal is incomplete: {why}"),
        });
    }
}

pub(super) fn show_view(
    view: View,
    engine: &crate::engine::Engine,
    ports: &mut Ports<'_>,
    shown: &mut Vec<View>,
) {
    if let View::AgentAdded {
        agent,
        parent,
        name,
    } = &view
    {
        ports.policy.started(*agent, name);
        if let Some(address) = crate::engine::address_of(engine, *agent) {
            ports.policy.addressed(*agent, *parent, address);
            ports.tools.addressed(*agent, *parent, address);
        }
    }
    if let View::Mode(mode) = &view {
        ports.policy.mode(mode);
    }
    if let View::Rewound { agent, keep } = &view {
        ports.policy.rewound(*agent, *keep);
    }
    if let View::Asked {
        request,
        agent,
        call,
        tool,
        question,
        detail,
        ..
    } = &view
        && let Some(journal) = ports.journal.as_deref_mut()
    {
        let right = crate::tool::asked_right(question.is_some(), tool, &detail.rung);
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a journal that cannot be written says so itself and refuses every later intent"
        )]
        let _ = journal.asked(*request, *agent, *call, right);
    }
    super::hosted(&view, engine, ports.tools);
    super::journal_end(&view, ports);
    shown.push(view);
}
