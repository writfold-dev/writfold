//! Agents, and the two effects the engine carries out itself: starting a
//! child and posting mail. Both are ordinary calls. They were judged at
//! their site like any other, and their results are recorded and released
//! the same way.
use super::{Agent, Engine};
use crate::{
    bus::Envelope,
    event::{Command, View},
    id::{AgentId, CallId},
    tool::{Call, Coverage, Kind, Outcome, Receipt, Status},
    turn::{Ended, Phase},
};

/// The authority to run one call. Its field is private to this module and
/// the only place that makes one is [`Engine::dispatch`], which runs only
/// when the proved turn kernel answered `Dispatch` for the agent's pending
/// call (#464). It is not `Clone`: one permit, one run.
#[derive(Debug, Eq, PartialEq)]
pub struct Permit {
    call: Call,
}

impl Permit {
    /// The call this permit runs.
    pub fn call(&self) -> &Call {
        &self.call
    }
}

fn report(status: Status, text: String) -> Outcome {
    Outcome {
        status,
        text,
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Unknown,
            lines: None,
        },
    }
}

impl Engine {
    pub(crate) fn add_agent(
        &mut self,
        name: &str,
        parent: Option<(AgentId, CallId)>,
    ) -> (AgentId, Vec<Command>) {
        let agent = AgentId(self.next_agent);
        self.next_agent = self.next_agent.saturating_add(1);
        self.agents.insert(
            agent,
            Agent {
                name: name.to_owned(),
                parent,
                turn: crate::turn::IDLE,
                pending: None,
                outcome: None,
                released: Vec::new(),
                deadline: None,
                last_text: String::new(),
                tokens: 0,
                prompt: None,
                stopped: Vec::new(),
            },
        );
        self.mail.open(agent);
        let show = Command::Show(View::AgentAdded {
            agent,
            parent: parent.map(|(id, _)| id),
            name: name.to_owned(),
        });
        (agent, vec![show])
    }

    /// The agent's pending call passed its site. Run it.
    pub(crate) fn dispatch(&mut self, agent: AgentId, out: &mut Vec<Command>) {
        let Some(call) = self.agents.get(&agent).and_then(|s| s.pending.clone()) else {
            return;
        };
        out.push(Command::Show(View::CallStarted {
            agent,
            call: call.id,
            tool: call.tool.clone(),
            subject: call.subject.clone(),
        }));
        match call.kind {
            Kind::Spawn => self.spawn(&call, out),
            Kind::Mail => self.post(&call, out),
            Kind::Read
            | Kind::Write
            | Kind::Shell
            | Kind::Kb
            | Kind::Skill
            | Kind::Deliver
            | Kind::Publish => out.push(Command::Dispatch {
                permit: Permit { call },
            }),
        }
    }

    /// Start a child: its task is the call's arguments, its name the
    /// subject. The parent's call stays running until the child's turn ends.
    fn spawn(&mut self, call: &Call, out: &mut Vec<Command>) {
        let (child, shown) = self.add_agent(&call.subject, Some((call.agent, call.id)));
        out.extend(shown);
        self.prompt(child, call.args.clone(), out);
    }

    /// Queue mail for the agent the subject names.
    fn post(&mut self, call: &Call, out: &mut Vec<Command>) {
        let to = self
            .agents
            .iter()
            .find(|(_, state)| state.name == call.subject)
            .map(|(id, _)| *id);
        let posted = to.map(|to| {
            self.mail.post(Envelope {
                seq: self.applied(),
                from: call.agent,
                to,
                text: call.args.clone(),
            })
        });
        let outcome = match posted {
            Some(Ok(())) => report(Status::Ok, format!("queued for {}", call.subject)),
            Some(Err(why)) => report(Status::Error, format!("not queued: {why:?}")),
            None => report(Status::Error, format!("no agent named {}", call.subject)),
        };
        self.returned(call.id, outcome, out);
    }

    /// An interrupted agent's children are interrupted with it, at any
    /// depth: no child outlives the turn that asked for it (#478). Each
    /// child's running call closes as uncertain, like its parent's.
    pub(crate) fn interrupt_children(&mut self, agent: AgentId, out: &mut Vec<Command>) {
        let children: Vec<AgentId> = self
            .agents
            .iter()
            .filter(|(_, state)| state.parent.is_some_and(|(parent, _)| parent == agent))
            .filter(|(_, state)| state.turn.phase != Phase::Idle)
            .map(|(id, _)| *id)
            .collect();
        for child in children {
            self.advance(child, crate::turn::Input::Interrupt, out);
        }
    }

    /// A child's turn ended: its last text is the result of the parent's
    /// spawn call, recorded and released like any other result.
    pub(crate) fn child_returned(
        &mut self,
        parent: AgentId,
        call: CallId,
        how: Ended,
        text: String,
        out: &mut Vec<Command>,
    ) {
        if self.phase(parent) != Some(Phase::Running(call)) {
            return;
        }
        let status = match how {
            Ended::Settled => Status::Ok,
            Ended::Unsettled | Ended::Declined | Ended::Held | Ended::Interrupted => Status::Error,
        };
        self.returned(call, report(status, text), out);
    }
}
