//! What the scene shows of mail (#528): the flag count on a recipient's
//! row, and a host block in a transcript at send and at delivery. A closed
//! block never changes, so the two are two blocks.
use super::{Block, BlockKind, Scene, block};
use crate::{decide::escape, drawn::drawn};
use writfold_harness::{bus::Sender, event::View, id::AgentId};

impl Scene {
    pub(super) fn name_of(&self, agent: AgentId) -> String {
        (self.agents.iter())
            .find(|row| row.agent == agent)
            .map_or_else(|| format!("agent {}", agent.0), |row| row.name.clone())
    }

    fn sender(&self, from: Sender) -> String {
        match from {
            Sender::Operator => "operator".to_owned(),
            Sender::Program => "program".to_owned(),
            Sender::Agent(agent) => self.name_of(agent),
        }
    }

    /// How many messages wait for an agent's next request: set when mail
    /// is queued, cleared by the request that carries it or by a bounce.
    pub fn mail_waiting(&self, agent: AgentId) -> u32 {
        (self.agents.iter())
            .find(|row| row.agent == agent)
            .map_or(0, |row| row.mail)
    }

    fn mail_count(&mut self, agent: AgentId, up: bool) {
        if let Some(row) = self.agents.iter_mut().find(|row| row.agent == agent) {
            row.mail = if up {
                row.mail.saturating_add(1)
            } else {
                row.mail.saturating_sub(1)
            };
        }
    }

    /// The operator's words are theirs as a prompt's are.
    fn mail_block(&mut self, agent: AgentId, head: String, body: &str, from: Sender) {
        let mut fresh: Block = block(agent, BlockKind::Host, head, false);
        let body = match from {
            Sender::Operator => crate::inert::shown(body, "    ", &[]).text,
            Sender::Agent(_) | Sender::Program => drawn(body),
        };
        fresh.lines = if body.is_empty() {
            0
        } else {
            body.split('\n').count()
        };
        fresh.body = body;
        self.push(fresh);
    }

    /// What the operator told a child stays readable in the main
    /// transcript (#985): the child's first words.
    fn told_child(&mut self, to: AgentId, name: &str, text: &str) {
        if to == AgentId::MAIN {
            return;
        }
        let words = text.split_whitespace().collect::<Vec<_>>();
        let first: Vec<&str> = words.iter().take(8).copied().collect();
        let more = if words.len() > 8 { "…" } else { "" };
        let row = format!("✉ to {name}: {}{more}", first.join(" "));
        let row = crate::decide::escape(&row);
        self.push(block(AgentId::MAIN, BlockKind::Notice, row, false));
    }

    fn mail_refused(&mut self, from: Sender, to: &str, reason: &str) {
        let place = match from {
            Sender::Agent(agent) => agent,
            Sender::Operator | Sender::Program => AgentId::MAIN,
        };
        let text = drawn(&format!("mail to {to} was not queued: {reason}"));
        self.push(block(place, BlockKind::Notice, text, false));
    }

    /// Apply one of the mail views.
    pub(super) fn mail(&mut self, view: &View) {
        match view {
            View::MailQueued { from, to, text } => {
                let (who, name) = (self.sender(*from), self.name_of(*to));
                self.mail_count(*to, true);
                let head =
                    format!("Mail({who} → {name}) · queued: delivered with {name}'s next request");
                self.mail_block(*to, head, text, *from);
                if *from == Sender::Operator {
                    self.told_child(*to, &name, text);
                }
            }
            View::MailDelivered { from, to, .. } => {
                let (who, name) = (self.sender(*from), self.name_of(*to));
                self.mail_count(*to, false);
                let head = format!("Mail({who} → {name}) · delivered with this request");
                self.mail_block(*to, head, "", *from);
            }
            View::MailBounced {
                from,
                to,
                text,
                reason,
            } => {
                let (who, name) = (self.sender(*from), self.name_of(*to));
                self.mail_count(*to, false);
                let head = format!("Mail({who} → {name}) · returned: {}", escape(reason));
                let place = match from {
                    Sender::Agent(agent) => *agent,
                    Sender::Operator | Sender::Program => *to,
                };
                self.mail_block(place, head, text, *from);
            }
            View::MailRefused {
                from, to, reason, ..
            } => self.mail_refused(*from, to, reason),
            View::AgentAdded { .. }
            | View::AgentModel { .. }
            | View::AgentStatus { .. }
            | View::Prompt { .. }
            | View::Text { .. }
            | View::Delta { .. }
            | View::CallStarted { .. }
            | View::CallOutput { .. }
            | View::CallFinished { .. }
            | View::Refused { .. }
            | View::Notice { .. }
            | View::Waiting { .. }
            | View::GivenBack { .. }
            | View::Usage { .. }
            | View::Limits { .. }
            | View::RequestFailed { .. }
            | View::Loaded { .. }
            | View::Branch(_)
            | View::Tree(_)
            | View::Reconciled { .. }
            | View::Abandoned(_)
            | View::OutOfRequests(_)
            | View::Ran(..)
            | View::Cleared(_)
            | View::Model(_)
            | View::Uncertain(_)
            | View::Injected { .. }
            | View::TurnEnded { .. }
            | View::Asked { .. }
            | View::Owes { .. }
            | View::Mode { .. }
            | View::Modes(_)
            | View::Closed { .. }
            | View::Approvals { .. }
            | View::Work { .. }
            | View::Rewound { .. }
            | View::Compacted { .. }
            | View::Task(_) => {}
        }
    }
}
