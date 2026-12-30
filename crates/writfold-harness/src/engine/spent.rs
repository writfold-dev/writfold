//! What each agent has spent (#850): requests as they leave, tokens as the
//! provider reports them. Accounting only: no decision reads it.
use super::Engine;
use crate::{
    event::{Command, Digest, Event, Released, Reply, Stated, Used, View},
    id::AgentId,
};

impl Engine {
    /// A request leaves with what it carries, and is counted.
    pub(super) fn send_request(
        &mut self,
        agent: AgentId,
        mut released: Vec<Released>,
        out: &mut Vec<Command>,
    ) {
        if self.reads_first(agent, &mut released, out) {
            return;
        }
        if self.maybe_cut_before(agent, &mut released, out) {
            return;
        }
        if let Some(state) = self.agents.get_mut(&agent) {
            state.used.requests = state.used.requests.saturating_add(1);
        }
        super::lifecycle::deliver_untold_on_request(self, agent, &mut released);
        // Before the count, so this request is counted on the model it names.
        if agent == AgentId::MAIN {
            self.note_main_request_sent();
            self.say_model(out);
        }
        self.show_spent(agent, out);
        out.push(Command::Request { agent, released });
    }

    /// No turn input, so it counts in any phase. A response that reported
    /// nothing leaves what the context held as it was last reported.
    /// What came with a response beside its words and calls: its counts
    /// and limits, its output items (read by no one here), and their end.
    pub(super) fn accounted(&mut self, event: Event, out: &mut Vec<Command>) {
        if let Event::ModelUsage {
            agent,
            used,
            stated,
        } = event
        {
            self.usage(agent, used, stated, out);
        } else if let Event::ItemsDropped { agent, why } = event {
            let pic_prefix = format!("{}\n", crate::tool::picture::TAKEN_OUT_SOURCE);
            let txt_prefix = format!("{}\n", crate::tool::withhold::WITHHELD_SOURCE);
            if let Some(text) = why.strip_prefix(&pic_prefix) {
                out.push(Command::Show(View::Injected {
                    agent,
                    source: crate::tool::picture::TAKEN_OUT_SOURCE.to_owned(),
                    text: text.to_owned(),
                }));
            } else if let Some(text) = why.strip_prefix(&txt_prefix) {
                out.push(Command::Show(View::Injected {
                    agent,
                    source: crate::tool::withhold::WITHHELD_SOURCE.to_owned(),
                    text: text.to_owned(),
                }));
            } else {
                out.push(Command::Show(View::Notice { agent, text: why }));
            }
        }
    }

    fn usage(
        &mut self,
        agent: AgentId,
        used: Used,
        stated: Option<Box<Stated>>,
        out: &mut Vec<Command>,
    ) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        state.used.ended(Reply::Answered {
            used,
            summary: false,
        });
        state.context = used.total.or(state.context);
        if used.total.is_some() {
            state.life.pending_picture_tokens = 0;
        }
        if let Some(stated) = stated {
            out.push(Command::Show(View::Limits {
                agent,
                request: state.used.requests,
                stated: *stated,
            }));
        }
        self.show_spent(agent, out);
    }

    /// A request beside the conversation (a cut's summary): counted, and
    /// what the context holds is unchanged. Charges one request against an
    /// open goal (#1602).
    pub(super) fn asked_aside(&mut self, agent: AgentId, digest: &Digest, out: &mut Vec<Command>) {
        if digest.used.is_none() {
            return;
        }
        if agent == AgentId::MAIN {
            self.goal_charge_one();
        }
        if let Some(state) = self.agents.get_mut(&agent) {
            state.used.requests = state.used.requests.saturating_add(1);
            if let Some(reply) = Reply::of_summary(digest) {
                state.used.ended(reply);
            }
        }
        self.show_spent(agent, out);
    }

    fn show_spent(&self, agent: AgentId, out: &mut Vec<Command>) {
        if let Some(state) = self.agents.get(&agent) {
            out.push(Command::Show(View::Usage {
                agent,
                spent: state.used,
                context: state.context,
            }));
        }
    }

    pub(super) fn request_failed(
        &mut self,
        agent: AgentId,
        reason: String,
        out: &mut Vec<Command>,
    ) {
        if let Some(state) = self.agents.get_mut(&agent) {
            state.used.ended(Reply::Failed);
        }
        let request = (self.agents.get(&agent)).map_or(0, |state| state.used.requests);
        self.show_spent(agent, out);
        out.push(Command::Show(View::RequestFailed {
            agent,
            request,
            reason,
        }));
    }
}
