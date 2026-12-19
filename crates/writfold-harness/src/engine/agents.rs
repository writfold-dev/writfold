//! Agents, and the two effects the engine carries out itself: starting a
//! child and posting mail. Both are ordinary calls. They were judged at
//! their site like any other, and their results are recorded and released
//! the same way.
use super::{Agent, Engine, Tree};
use crate::{
    event::{Command, Released, View},
    id::{AgentId, CallId},
    tool::{Call, Coverage, Kind, Outcome, Receipt, Status},
    turn::{Ended, Phase},
};
use writfold_core::native::{
    batch,
    budget::{self, Budget},
    fleet::{self, Admit, Holder},
    grants::{self, Grants},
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

pub(super) fn report(status: Status, text: String) -> Outcome {
    reported(status, text, None)
}

/// A report, with the agent it came from as the receipt's source.
fn reported(status: Status, text: String, from: Option<AgentId>) -> Outcome {
    Outcome {
        status,
        text,
        receipt: Receipt {
            record: None,
            source: from.map(|agent| format!("agent:{}", agent.0)),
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
        budget: Budget,
        grants: Grants,
    ) -> (AgentId, Vec<Command>) {
        let agent = AgentId(self.next_agent);
        self.next_agent = self.next_agent.saturating_add(1);
        let address = self.address_for(parent.map(|(id, _)| id), name);
        self.agents.insert(
            agent,
            Agent {
                address,
                finished: false,
                hold: None,
                parent,
                turn: crate::turn::IDLE,
                batch: batch::empty(),
                calls: Vec::new(),
                budget,
                grants,
                tree: Tree::Shared,
                spent: false,
                released: Vec::new(),
                deadline: None,
                last_text: String::new(),
                tail: String::new(),
                tally: Default::default(),
                cut: String::new(),
                tokens: 0,
                context: 0,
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

    /// The call at `pos` of the agent's step passed its site. Run it.
    pub(crate) fn dispatch(&mut self, agent: AgentId, pos: usize, out: &mut Vec<Command>) {
        let Some(call) = self
            .agents
            .get(&agent)
            .and_then(|s| s.calls.get(pos))
            .map(|held| held.call.clone())
        else {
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
    /// subject. The parent's call stays running until the child's turn
    /// ends. The budget kernel decides whether it may start and what it
    /// gets (#525); a refused spawn is a call that ran and failed.
    fn spawn(&mut self, call: &Call, out: &mut Vec<Command>) {
        let Some(parent) = self.agents.get(&call.agent) else {
            return;
        };
        let (left, kid, verdict) =
            budget::child(parent.budget, budget::DEFAULT_FUEL, budget::DEFAULT_LIVE);
        let why = match verdict {
            budget::Verdict::Granted => None,
            budget::Verdict::NoDepth => Some("no deeper level of children is allowed"),
            budget::Verdict::Full => Some("the most live children is reached"),
            budget::Verdict::Overflow => Some("the request account is full"),
        };
        let options = super::spawn_args::options(&call.args);
        let asks = Grants {
            write: false,
            ..super::CHILD_ASKS
        };
        let lent = grants::lend(parent.grants, asks);
        let holder = match self.writer {
            Some(who) if who == call.agent => Holder::Parent,
            None => Holder::Free,
            Some(_) => Holder::Other,
        };
        let admitted = fleet::admit(options.write, parent.grants.write, options.own, holder);
        let tree = if admitted == Admit::Own {
            fleet::fresh(self.last_tree)
        } else {
            None
        };
        let mayless = !parent.grants.write;
        let why = match (why, &lent, admitted) {
            (Some(why), ..) => Some(why.to_owned()),
            (None, None, _) => Some("this agent is not granted to spawn".to_owned()),
            (None, _, Admit::Refuse) if mayless => {
                Some("this agent may not write, so it cannot give write".to_owned())
            }
            (None, _, Admit::Refuse) => Some(
                "the shared tree has a writer; next: spawn it in a tree of its own, with {\"tree\": \"own\"}"
                    .to_owned(),
            ),
            (None, _, Admit::Own) if !self.own_trees || tree.is_none() => Some(
                "a tree of its own is not available here; next: spawn it without write, or wait for the writer"
                    .to_owned(),
            ),
            _ => None,
        };
        if let Some(why) = why {
            let text = format!("not started: {why}");
            self.returned(call.id, report(Status::Error, text), out);
            return;
        }
        let (kept, mut held) = lent.unwrap_or((super::CHILD_ASKS, super::CHILD_ASKS));
        held.write = matches!(admitted, Admit::Lend | Admit::Own);
        if let Some(parent) = self.agents.get_mut(&call.agent) {
            parent.budget = left;
            parent.grants = kept;
        }
        let (child, shown) = self.add_agent(&call.subject, Some((call.agent, call.id)), kid, held);
        if let (Admit::Lend, Some(state)) = (admitted, self.agents.get_mut(&child)) {
            state.tree = Tree::Shared;
        }
        if let (Admit::Own, Some(number), Some(state)) =
            (admitted, tree, self.agents.get_mut(&child))
        {
            state.tree = Tree::Own(number);
            self.last_tree = number;
        }
        if admitted == Admit::Lend {
            self.writer = Some(child);
        }
        out.extend(shown);
        // The parent learns where its child can be reached.
        let address = self.agents.get(&child).map(|state| state.address.clone());
        if let (Some(address), Some(parent)) = (address, self.agents.get_mut(&call.agent)) {
            parent.released.push(Released::Note {
                source: "spawn".to_owned(),
                text: format!("{} is at address {address}", call.subject),
            });
        }
        self.prompt(child, options.task, out);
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
            self.interrupt(child, out);
        }
    }

    /// A child's turn ended: its last text is the result of the parent's
    /// spawn call, recorded and released like any other result.
    pub(crate) fn child_returned(
        &mut self,
        (parent, call): (AgentId, CallId),
        (from, how): (AgentId, Ended),
        (text, coverage): (String, Coverage),
        out: &mut Vec<Command>,
    ) {
        if !self.is_running(parent, call) {
            return;
        }
        let status = match how {
            Ended::Settled => Status::Ok,
            Ended::Unsettled | Ended::Declined | Ended::Held | Ended::Interrupted => Status::Error,
        };
        let mut outcome = reported(status, text, Some(from));
        outcome.receipt.coverage = coverage;
        self.returned(call, outcome, out);
    }
}
