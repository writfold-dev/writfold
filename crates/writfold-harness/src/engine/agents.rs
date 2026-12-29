//! Agents, and the two effects the engine carries out itself: starting a
//! child and posting mail. Both are ordinary calls. They were judged at
//! their site like any other, and their results are recorded and released
//! the same way.
use super::spawn_args::{asked, refusal};
use super::{Agent, Engine, Tree};
use crate::profile::{ALL_ACTS, Rows, acts_named, child_asks, effect_names, lacks_from, meet_acts};
use crate::{
    event::{Command, Released, Spent, View},
    id::{AgentId, CallId},
    tool::{Allowed, Call, Coverage, Kind, Outcome, Receipt, Status},
    turn::{Ended, Phase},
};
use writfold_core::native::{
    authority::Act,
    batch,
    budget::{self, Budget},
    fleet::{self, Admit, Holder},
    grants,
};

impl Agent {
    /// Whether this agent holds `act`.
    pub(crate) fn holds(&self, act: Act) -> bool {
        !self.lacks.contains(&act)
    }

    /// The acts this agent holds, in canonical order.
    pub(crate) fn held_acts(&self) -> Vec<Act> {
        ALL_ACTS
            .into_iter()
            .filter(|act| self.holds(*act))
            .collect()
    }

    /// Remove `act` from what this agent holds.
    pub(crate) fn drop_act(&mut self, act: Act) {
        if !self.lacks.contains(&act) {
            self.lacks.push(act);
        }
    }

    /// Restore `act` to what this agent holds.
    pub(crate) fn give_act(&mut self, act: Act) {
        self.lacks.retain(|a| *a != act);
    }
}

/// The authority to run one call. Its field is private to this module and
/// the only place that makes one is [`Engine::dispatch`], which runs only
/// when the proved turn kernel answered `Dispatch` for the agent's pending
/// call (#464). It is not `Clone`: one permit, one run.
#[derive(Debug, Eq, PartialEq)]
pub struct Permit {
    call: Call,
    allowed: Allowed,
}

impl Permit {
    /// The permit for `call`: only the engine makes one, after a kernel
    /// said the call may run.
    pub(super) fn of(call: Call, allowed: Allowed) -> Self {
        Self { call, allowed }
    }

    /// The call this permit runs.
    pub fn call(&self) -> &Call {
        &self.call
    }

    /// What the call was judged to hold.
    pub fn allowed(&self) -> &Allowed {
        &self.allowed
    }
}

pub(super) fn report(status: Status, text: String) -> Outcome {
    reported(status, text, None)
}

/// The child's status is known before its report is sealed, counted or judged.
pub(super) fn child_status(how: Ended) -> Status {
    match how {
        Ended::Settled => Status::Ok,
        Ended::Unsettled | Ended::Declined | Ended::Held | Ended::Interrupted => Status::Error,
    }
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
    /// What `agent` may ask the operator for (#552), by act.
    pub fn askable_of(&self, agent: AgentId) -> Option<&[Act]> {
        self.agents
            .get(&agent)
            .map(|state| state.askable.as_slice())
    }

    pub(crate) fn add_agent(
        &mut self,
        name: &str,
        parent: Option<(AgentId, CallId)>,
        budget: Budget,
        held: Vec<Act>,
    ) -> (AgentId, Vec<Command>) {
        let agent = AgentId(self.next_agent);
        self.next_agent = self.next_agent.saturating_add(1);
        let above = parent.map(|(id, _)| id);
        let called = match above {
            Some(_) => super::spawn_args::plain(name),
            None => name.to_owned(),
        };
        let address = self.address_for(above, &called);
        let former = self.former_address(above, name);
        let lacks = lacks_from(&held);
        self.agents.insert(
            agent,
            Agent {
                address,
                former,
                askable: held,
                finished: false,
                sealing: None,
                sealed: None,
                unchecked: None,
                hold: None,
                parent,
                turn: crate::turn::IDLE,
                batch: batch::empty(),
                calls: Vec::new(),
                budget,
                sharing: (0, 0),
                lacks,
                lent_plan: false,
                tree: Tree::Shared,
                spent: false,
                warned: false,
                asked: None,
                unwritten: 0,
                released: Vec::new(),
                resume_note: None,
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
                passed_owed: Vec::new(),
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
            | Kind::Commit
            | Kind::Web
            | Kind::Report
            | Kind::Worktree => {
                let allowed = self.allowed_at(agent, pos);
                self.count_unasked(&allowed);
                out.push(Command::Dispatch {
                    permit: Permit { call, allowed },
                });
            }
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
        let named = options.requests.map(|_| fuel);
        let why = super::allowance::unmet((verdict, kid.fuel), named, parent.budget.fuel);
        let asks = asked(&mut options, profile.as_ref());
        let parent_held = parent.held_acts();
        let parent_spawn = parent.holds(Act::Spawn);
        let parent_plan = parent.holds(Act::Plan);
        let parent_write = parent.holds(Act::Write);
        let lent = grants::lend(parent_spawn, parent_plan, asks.contains(&Act::Plan));
        let holder = self.holder(call.agent);
        let admitted = fleet::admit(options.write, parent_write, options.own, holder);
        let tree = if admitted == Admit::Own {
            fleet::fresh(self.last_tree)
        } else {
            None
        };
        let why = refusal(
            why.as_deref(),
            lent.is_some(),
            admitted,
            !parent_write,
            self.own_trees && tree.is_some(),
        );
        // Either refusal is made before the child starts: it costs no
        // request and takes no budget.
        let picked = match why {
            Some(why) => Err(format!("not started: {why}")),
            // A call that got here was held or answered, so a model on no
            // list is this child's (#1350).
            None => self.pick_model(&options, profile.as_ref(), self.added(call)),
        };
        let picked = match picked {
            Ok(picked) => picked,
            Err(text) => {
                self.returned(call.id, report(Status::Error, text), out);
                return;
            }
        };
        let (kept_plan, kid_plan) = lent.unwrap_or((parent_plan, false));
        let mut held = if lent.is_some() {
            meet_acts(&asks, &parent_held)
        } else {
            child_asks()
        };
        if !kid_plan {
            held.retain(|act| *act != Act::Plan);
        }
        if matches!(admitted, Admit::Lend | Admit::Own) {
            if !held.contains(&Act::Write) {
                held.push(Act::Write);
            }
        } else {
            held.retain(|act| *act != Act::Write);
        }
        if let Some(parent) = self.agents.get_mut(&call.agent) {
            parent.budget = left;
            if parent_plan && !kept_plan {
                parent.drop_act(Act::Plan);
                parent.lent_plan = true;
            }
        }
        let (askable, given) = self.askable_for(
            call.agent,
            parent_spawn,
            (
                &options.askable,
                profile.as_ref().and_then(|p| p.askable.as_deref()),
            ),
        );
        let (child, mut shown) =
            self.add_agent(&call.subject, Some((call.agent, call.id)), kid, held);
        if let Some(state) = self.agents.get_mut(&child) {
            state.askable = askable;
            state.asked = options.requests;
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
        let at = out.len();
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
        // Said before its tree is made.
        if !self.lacks(child).is_empty() {
            out.insert(at, Command::HeldIn);
        }
    }

    /// The parent learns where its child can be reached, and what it may ask.
    fn tell_parent(&mut self, call: &Call, child: AgentId, given: &str) {
        let address = self.agents.get(&child).map(|state| state.address.clone());
        let asked = &call.subject;
        let called = super::spawn_args::plain(asked);
        let named = match called == *asked {
            true => called,
            false => format!("{called} (asked for as {asked:?})"),
        };
        if let (Some(address), Some(parent)) = (address, self.agents.get_mut(&call.agent)) {
            parent.released.push(Released::Note {
                source: "spawn".to_owned(),
                text: format!("{named} is at address {address}; {given}"),
            });
        }
    }

    /// What a child may ask the operator for: what its spawn named, met with
    /// what its parent may ask for, nothing by default (#552, #1353); and the
    /// spawn result's line saying so.
    fn askable_for(
        &self,
        parent: AgentId,
        parent_spawn: bool,
        (named, declared): (&[String], Option<&[Act]>),
    ) -> (Vec<Act>, String) {
        let named = acts_named(named.iter().map(String::as_str)).unwrap_or_default();
        // A profile's list is what it may ask; the spawn's list, when it has
        // one, can only narrow it (the meet).
        let named = match declared {
            None => named,
            Some(declared) if named.is_empty() => declared.to_vec(),
            Some(declared) => meet_acts(&named, declared),
        };
        let theirs = self
            .agents
            .get(&parent)
            .map(|p| p.askable.as_slice())
            .unwrap_or_default();
        let askable = if parent_spawn {
            meet_acts(&named, theirs)
        } else {
            Vec::new()
        };
        let (given, all) = (effect_names(&askable), effect_names(&named));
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
        (from, how, stopped): (AgentId, Ended, bool),
        (text, coverage): (String, Coverage),
        said: String,
        out: &mut Vec<Command>,
    ) {
        if !self.is_running(parent, call) {
            return;
        }
        let status = child_status(how);
        if let Some(held) = (self.agents.get_mut(&parent))
            .and_then(|state| state.calls.iter_mut().find(|held| held.call.id == call))
        {
            held.child_said = Some(said);
            held.child_status = Some(status);
        }
        let mut outcome = reported(status, text, Some(from));
        outcome.receipt.coverage = coverage;
        if how == Ended::Interrupted && stopped {
            outcome.did = vec![crate::did::Did::Stopped];
        }
        self.returned(call, outcome, out);
    }
}
