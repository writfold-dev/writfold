//! Agents, and the two effects the engine carries out itself: starting a
//! child and posting mail. Both are ordinary calls. They were judged at
//! their site like any other, and their results are recorded and released
//! the same way.
use super::{Agent, Engine, Tree};
use crate::profile::{Profile, Rows, effect_names, grants_named};
use crate::{
    event::{Command, Released, Spent, View},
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
    /// The call asked for a rung above standing and was cleared for it.
    cleared: bool,
}

impl Permit {
    /// The permit for `call`: only the engine makes one, after a kernel
    /// said the call may run.
    pub(super) fn of(call: Call) -> Self {
        let cleared = crate::standings::above_standing(&call);
        Self { call, cleared }
    }

    /// The call this permit runs.
    pub fn call(&self) -> &Call {
        &self.call
    }

    /// Whether the call's reach (the network, folders, outside the
    /// sandbox) was cleared by a standing the operator holds or by their
    /// approval: a call that asked for none has nothing to clear.
    pub fn cleared(&self) -> bool {
        self.cleared
    }
}

pub(super) fn report(status: Status, text: String) -> Outcome {
    reported(status, text, None)
}

/// A report, with the agent it came from as the receipt's source.
fn reported(status: Status, text: String, from: Option<AgentId>) -> Outcome {
    Outcome {
        did: Vec::new(),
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

/// What a spawn's result says of what the child may ask the operator for,
/// and what it asked for and was not given (#552).
fn asking_line(given: &[&str], dropped: &[&str]) -> String {
    let said = |names: &[&str]| match names {
        [] => "nothing".to_owned(),
        _ => names.join(", "),
    };
    let mut line = format!("it may ask the operator for: {}", said(given));
    if !dropped.is_empty() {
        line.push_str(&format!(" (dropped: {})", said(dropped)));
    }
    line
}

impl Engine {
    /// What `agent` may ask the operator for (#552).
    pub fn askable_of(&self, agent: AgentId) -> Option<Grants> {
        self.agents.get(&agent).map(|state| state.askable)
    }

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
                askable: grants,
                finished: false,
                sealing: None,
                sealed: None,
                hold: None,
                parent,
                turn: crate::turn::IDLE,
                batch: batch::empty(),
                calls: Vec::new(),
                budget,
                sharing: (0, 0),
                grants,
                tree: Tree::Shared,
                spent: false,
                released: Vec::new(),
                reads: Default::default(),
                reading: None,
                paid: false,
                left: 0,
                prompt_brings: None,
                deadline: None,
                last_text: String::new(),
                tail: String::new(),
                said_before: String::new(),
                tally: Default::default(),
                cut: String::new(),
                used: Spent {
                    granted: parent.is_some().then_some(budget.granted),
                    ..Spent::default()
                },
                context: None,
                prompt: None,
                prompts: Vec::new(),
                stopped: Vec::new(),
                owed: None,
                brought: Vec::new(),
                carried: Vec::new(),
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
            Kind::Ask => self.question(&call, out),
            Kind::Write if call.tool == "adopt" => self.adopt(&call, out),
            Kind::Read
            | Kind::Write
            | Kind::Shell
            | Kind::Kb
            | Kind::Skill
            | Kind::Deliver
            | Kind::Publish
            | Kind::Web
            | Kind::Report => out.push(Command::Dispatch {
                permit: Permit {
                    cleared: crate::standings::above_standing(&call),
                    call,
                },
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
        // A declared profile says what the child asks for (#531); the kernel
        // below still narrows it by what the parent holds.
        let profile = self.profiles.get(&call.subject).cloned();
        let mut options = super::spawn_args::options(&call.args);
        let declared = profile.as_ref().and_then(|profile| profile.fuel);
        // A number the model names may take the parent's part of the share;
        // a profile's budget stays its ceiling.
        let fuel = match options.requests {
            Some(named) => declared.map_or(named, |most| named.min(most)),
            None => declared.unwrap_or(self.limits.child_fuel),
        };
        let (held, together) = parent.sharing;
        let cap = budget::share(held, together, options.requests.is_some());
        let (left, kid, verdict) = budget::child(parent.budget, fuel, cap, self.limits.live);
        let why = match verdict {
            budget::Verdict::Granted => None,
            budget::Verdict::NoDepth => Some("no deeper level of children is allowed"),
            budget::Verdict::Full => Some("the most live children is reached"),
            budget::Verdict::Overflow => Some("the request account is full"),
            budget::Verdict::NoRequests => Some(
                "no model request is left to give it; next: do this task yourself, or ask for fewer children at once",
            ),
        };
        let asks = asked(&mut options, profile.as_ref());
        let parent_held = parent.grants;
        let lent = grants::lend(parent.grants, asks);
        let holder = self.holder(call.agent);
        let admitted = fleet::admit(options.write, parent.grants.write, options.own, holder);
        let tree = if admitted == Admit::Own {
            fleet::fresh(self.last_tree)
        } else {
            None
        };
        let why = refusal(
            why,
            lent.is_some(),
            admitted,
            !parent.grants.write,
            self.own_trees && tree.is_some(),
        );
        // Either refusal is made before the child starts: it costs no
        // request and takes no budget.
        let picked = match why {
            Some(why) => Err(format!("not started: {why}")),
            None => self.pick_model(&options, profile.as_ref()),
        };
        let picked = match picked {
            Ok(picked) => picked,
            Err(text) => {
                self.returned(call.id, report(Status::Error, text), out);
                return;
            }
        };
        let (kept, mut held) = lent.unwrap_or((super::CHILD_ASKS, super::CHILD_ASKS));
        held.write = matches!(admitted, Admit::Lend | Admit::Own);
        if let Some(parent) = self.agents.get_mut(&call.agent) {
            parent.budget = left;
            parent.grants = kept;
        }
        let (askable, given) = self.askable_for(
            call.agent,
            parent_held,
            (&options.askable, profile.as_ref().and_then(|p| p.askable)),
        );
        let (child, mut shown) =
            self.add_agent(&call.subject, Some((call.agent, call.id)), kid, held);
        if let Some(state) = self.agents.get_mut(&child) {
            state.askable = askable;
        }
        self.place(child, (admitted, tree), &mut shown);
        out.extend(shown);
        let given = Self::name_model(child, picked, given, out);
        self.tell_parent(call, child, &given);
        let rows = profile.map(|profile| profile.rows).unwrap_or_default();
        self.start_rows(child, rows, out);
        let task = super::steer::Waiting {
            text: options.task,
            brings: None,
        };
        self.prompt(child, task, out);
    }

    /// Where the child works: the shared tree it was lent, or a tree of its
    /// own, which the edge is told to make (#526).
    fn place(
        &mut self,
        child: AgentId,
        (admitted, tree): (Admit, Option<u64>),
        out: &mut Vec<Command>,
    ) {
        if admitted == Admit::Lend {
            self.writer = Some(child);
        }
        let Some(state) = self.agents.get_mut(&child) else {
            return;
        };
        match (admitted, tree) {
            (Admit::Lend, _) => state.tree = Tree::Shared,
            (Admit::Own, Some(number)) => {
                state.tree = Tree::Own(number);
                self.last_tree = number;
                out.push(Command::Tree {
                    agent: child,
                    number,
                });
            }
            _ => {}
        }
    }

    /// The parent learns where its child can be reached, and what it may ask.
    fn tell_parent(&mut self, call: &Call, child: AgentId, given: &str) {
        let address = self.agents.get(&child).map(|state| state.address.clone());
        if let (Some(address), Some(parent)) = (address, self.agents.get_mut(&call.agent)) {
            parent.released.push(Released::Note {
                source: "spawn".to_owned(),
                text: format!("{} is at address {address}; {given}", call.subject),
            });
        }
    }

    /// What a child may ask the operator for: what its spawn named, met with
    /// what its parent may ask for (`askable_narrow`), nothing by default
    /// (#552); and the spawn result's line saying so.
    fn askable_for(
        &self,
        parent: AgentId,
        held: Grants,
        (named, declared): (&[String], Option<Grants>),
    ) -> (Grants, String) {
        let named = grants_named(named.iter().map(String::as_str)).unwrap_or(super::NO_GRANTS);
        // A profile's list is what it may ask; the spawn's list, when it has
        // one, can only narrow it (the meet).
        let named = match declared {
            None => named,
            Some(declared) if named == super::NO_GRANTS => declared,
            Some(declared) => grants::meet(named, declared),
        };
        let theirs = self
            .agents
            .get(&parent)
            .map_or(super::NO_GRANTS, |p| p.askable);
        let askable = grants::askable_child(held, theirs, named).unwrap_or(super::NO_GRANTS);
        let (given, all) = (effect_names(askable), effect_names(named));
        let dropped: Vec<&str> = all.into_iter().filter(|n| !given.contains(n)).collect();
        (askable, asking_line(&given, &dropped))
    }

    /// Who holds the shared tree's write, as `agent` sees it.
    fn holder(&self, agent: AgentId) -> Holder {
        match self.writer {
            Some(who) if who == agent => Holder::Parent,
            None => Holder::Free,
            Some(_) => Holder::Other,
        }
    }

    /// A profile's instructions and skills are the child's own context,
    /// before its task (#531).
    fn start_rows(&mut self, child: AgentId, rows: Rows, out: &mut Vec<Command>) {
        for (at, (source, text)) in rows.iter().enumerate() {
            if let Some(state) = self.agents.get_mut(&child) {
                // The child holds the profile's own bytes, not a copy.
                state.released.push(Released::Start {
                    rows: rows.clone(),
                    at,
                });
            }
            if let Some(skill) = source.strip_prefix("skill:") {
                out.push(Command::Loaded {
                    agent: child,
                    skill: skill.to_owned(),
                });
            }
            out.push(Command::Show(View::Injected {
                agent: child,
                source: source.clone(),
                text: text.clone(),
            }));
        }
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
        said: String,
        out: &mut Vec<Command>,
    ) {
        if !self.is_running(parent, call) {
            return;
        }
        let status = match how {
            Ended::Settled => Status::Ok,
            Ended::Unsettled | Ended::Declined | Ended::Held | Ended::Interrupted => Status::Error,
        };
        if let Some(held) = (self.agents.get_mut(&parent))
            .and_then(|state| state.calls.iter_mut().find(|held| held.call.id == call))
        {
            held.child_said = Some(said);
            held.child_status = Some(status);
        }
        let mut outcome = reported(status, text, Some(from));
        outcome.receipt.coverage = coverage;
        self.returned(call, outcome, out);
    }
}

/// What the child asks for: its profile's, or the plain child's.
fn asked(options: &mut super::spawn_args::Options, profile: Option<&Profile>) -> Grants {
    match profile {
        Some(profile) => {
            options.own |= profile.own;
            options.write |= profile.asks.write || profile.own;
            profile.asks
        }
        None => Grants {
            write: false,
            ..super::CHILD_ASKS
        },
    }
}

/// Why a spawn is not started, if it is: the budget's reason first, then the
/// grants, then the tree's.
fn refusal(
    budget: Option<&str>,
    lent: bool,
    admitted: Admit,
    mayless: bool,
    own: bool,
) -> Option<String> {
    match (budget, lent, admitted) {
        (Some(why), ..) => Some(why.to_owned()),
        (None, false, _) => Some("this agent is not granted to spawn".to_owned()),
        (None, _, Admit::Refuse) if mayless => {
            Some("this agent may not write, so it cannot give write".to_owned())
        }
        (None, _, Admit::Refuse) => Some(
            "the shared tree has a writer; next: spawn it in a tree of its own, with {\"tree\": \"own\"}"
                .to_owned(),
        ),
        (None, _, Admit::Own) if !own => Some(
            "a tree of its own is not available here; next: spawn it without write, or wait for the writer"
                .to_owned(),
        ),
        _ => None,
    }
}
