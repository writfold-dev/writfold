//! A single-threaded driver: it carries out the engine's commands with
//! the given ports and feeds what happened back as events.
//!
//! Tests and the mock demo use it as is. The interactive edge does the
//! same work across threads, with [`crate::intake::Intake`] in front of
//! the engine; the engine cannot tell the difference.
use crate::{
    engine::Engine,
    event::{Command, Event, View},
    port::{Asked, Journal, Model, Policy, Tools},
    tool::{Allowed, Call, Outcome, failed},
};
use std::collections::VecDeque;

mod aside;
mod journaled;
mod replies;
/// What the host is told of a view before the operator sees it. Every way a
/// view reaches them passes here.
fn hosted(view: &View, tools: &dyn Tools) {
    if let View::Mode(mode) = view {
        tools.mode(mode);
    }
}

/// The journal's line of a turn that had no model request left (#1581).
fn journal_end(view: &View, ports: &mut Ports<'_>) {
    if let View::OutOfRequests(allowance) = view
        && let Some(journal) = ports.journal.as_deref_mut()
    {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a journal that cannot be written says so itself and refuses every later intent"
        )]
        let _ = journal.out_of_requests(*allowance);
    }
}

#[cfg(test)]
mod request;
#[cfg(test)]
mod rewind;
mod wayout;

pub use aside::Aside;

/// What the driver needs from the outside.
pub struct Ports<'a> {
    pub model: &'a mut dyn Model,
    pub policy: &'a mut dyn Policy,
    pub tools: &'a dyn Tools,
    /// `None` keeps no journal: a call then runs with no intent on record,
    /// which only tests and the mock demo do.
    pub journal: Option<&'a mut dyn Journal>,
}

/// Where an event that goes first enters the queue: behind the last such one
/// that waits, and behind what opens the session. The law: those that go first
/// keep the order they were given among themselves, so do the others, and a
/// new first one passes only others that do not open the session.
/// A stop alone goes before everything ([`Driver::interrupt`]): it only takes
/// away.
fn place(waiting: &VecDeque<Event>) -> usize {
    let kept = |event: &Event| event.goes_first() || event.opens();
    match waiting.iter().rposition(kept) {
        Some(last) => last.saturating_add(1), // behind the last one that keeps its place
        None => 0,                            // none waits: to the front
    }
}

/// Events waiting for the engine, in order.
#[derive(Debug, Default)]
pub struct Driver {
    queue: VecDeque<Event>,
    /// The model requests the engine asked for since the queue last
    /// emptied. They are put to the model together, so children that are
    /// ready at the same time are asked at the same time (#526).
    requests: Vec<(crate::id::AgentId, Vec<crate::event::Released>)>,
    /// The releases of a session that keeps no journal, folded the same
    /// way; unused when there is one.
    unjournaled: Vec<crate::engine::report::Release>,
    /// A summary to ask the model for once the queue is empty, so the
    /// screen says so first.
    digest: Option<(crate::id::AgentId, usize, String)>,
    /// Calls the engine let go that have not run yet. A call runs in the
    /// next step, so what the screen is told of its start is out first
    /// (#871).
    runs: VecDeque<Call>,
    /// What an event applied beside running work asked for (`aside`).
    held: Vec<Command>,
    /// What each child is to read with its next result.
    notes: std::collections::BTreeMap<crate::id::AgentId, String>,
    /// The last time sampled that the engine was not given.
    clock: Option<u64>,
}

fn missing(call: &Call) -> Outcome {
    failed(format!("no tool named {}", call.tool))
}

impl Driver {
    pub fn push(&mut self, event: Event) {
        if let Some(now_ms) = self.clock.take() {
            self.push_time(now_ms);
        }
        self.queue.push_back(event);
    }

    /// The operator stops an agent: applied before anything that waits, so
    /// no call of it starts once the stop is known (#871).
    pub fn interrupt(&mut self, agent: crate::id::AgentId) {
        self.queue.push_front(Event::Interrupt { agent });
    }

    /// For a test: a command the engine gave, to be carried out next.
    #[cfg(test)]
    pub(crate) fn given(&mut self, command: Command) {
        self.held.push(command);
    }

    /// An event that goes first, put among those that wait ([`place`]).
    pub fn ahead(&mut self, event: Event) {
        let at = place(&self.queue);
        self.queue.insert(at, event);
    }

    /// Queue the time the edge sampled. Time only moves forward, so a tick
    /// still waiting at the back of the queue is replaced by the newer one
    /// instead of piling up behind slow work.
    pub fn push_time(&mut self, now_ms: u64) {
        match self.queue.back_mut() {
            Some(Event::Tick { now_ms: waiting }) => *waiting = (*waiting).max(now_ms),
            _ => self.queue.push_back(Event::Tick { now_ms }),
        }
    }

    /// The time an idle edge sampled. The engine is given it when that ends
    /// something, else just before the next event, so a session nobody types
    /// in has nothing to journal (#876).
    pub fn beat(&mut self, now_ms: u64, engine: &Engine) {
        let now_ms = self.clock.map_or(now_ms, |held| held.max(now_ms));
        if engine.expires_at().is_some_and(|at| at <= now_ms) {
            self.clock = None;
            self.push_time(now_ms);
        } else {
            self.clock = Some(now_ms);
        }
    }

    /// Whether an event waits: a request the model has yet to be asked
    /// does not count, it is put when the events are done.
    pub fn has_events(&self) -> bool {
        !self.queue.is_empty() || !self.runs.is_empty()
    }

    pub fn idle(&self) -> bool {
        !self.has_events()
            && self.held.is_empty()
            && self.requests.is_empty()
            && self.digest.is_none()
    }

    /// Apply one waiting event. `None` when nothing waits.
    pub fn pump(&mut self, engine: &mut Engine, ports: &mut Ports<'_>) -> Option<Vec<View>> {
        self.pump_beside(engine, ports, None)
    }

    /// The same, hearing the operator while a request or a call is out.
    pub fn pump_beside(
        &mut self,
        engine: &mut Engine,
        ports: &mut Ports<'_>,
        aside: Option<&mut Aside<'_>>,
    ) -> Option<Vec<View>> {
        let mut shown = Vec::new();
        for text in ports.tools.notices() {
            let agent = crate::id::AgentId::MAIN;
            shown.push(View::Notice { agent, text });
        }
        for path in ports.tools.lost_work() {
            self.ahead(Event::Work(crate::event::WorkAsk::Gone { path }));
        }
        for command in std::mem::take(&mut self.held) {
            self.carry_out(command, ports, &mut shown);
        }
        let first = self.queue.iter().any(Event::goes_first);
        if !first && let Some(call) = self.runs.pop_front() {
            if engine.passed_by_session(&call) {
                let starting = Event::Starting {
                    agent: call.agent,
                    call: call.id,
                };
                self.note(&starting, ports.journal.as_deref_mut(), &mut shown);
                for command in engine.step(starting) {
                    self.carry_out(command, ports, &mut shown);
                }
            }
            match engine.at_start(&call) {
                Ok(allowed) => self.run((&call, &allowed), engine, ports, aside),
                Err(why) => self.push(Event::ToolReturned {
                    call: call.id,
                    outcome: failed(why),
                }),
            }
            return Some(shown);
        }
        let Some(event) = self.queue.pop_front() else {
            let asked = if self.digest.is_some() {
                self.ask_digest(engine, ports, aside)
            } else {
                self.ask_model(engine, ports, aside)
            };
            return (asked || !shown.is_empty()).then_some(shown);
        };
        let event = aside::told(event, ports.tools);
        self.note(&event, ports.journal.as_deref_mut(), &mut shown);
        for command in engine.step(event) {
            self.carry_out(command, ports, &mut shown);
        }
        // A turn can end while its request waits (#1850). Keep the journaled
        // rows in its conversation, as on replay, but never send the request.
        self.requests.retain(|(agent, released)| {
            if engine.phase(*agent) == Some(crate::turn::Phase::Model) {
                return true;
            }
            ports
                .model
                .recall(*agent, crate::port::Past::Released(released));
            false
        });
        Some(shown)
    }

    /// Pump until nothing waits or `fuel` events were applied.
    pub fn settle(&mut self, engine: &mut Engine, ports: &mut Ports<'_>, fuel: usize) -> Vec<View> {
        let mut shown = Vec::new();
        for _ in 0..fuel {
            match self.pump(engine, ports) {
                Some(views) => shown.extend(views),
                None => break,
            }
        }
        shown
    }

    /// Ask the policy at a site, and queue its verdict. After a call
    /// settled, read again what Core says is owed (a view, never a guess).
    fn consulted(
        &mut self,
        (site, agent, call, outcome, said): (
            crate::site::Site,
            crate::id::AgentId,
            Option<&crate::tool::Call>,
            Option<&crate::tool::Outcome>,
            Option<&str>,
        ),
        consult: crate::id::Consult,
        ports: &mut Ports<'_>,
        shown: &mut Vec<View>,
    ) {
        let verdict = ports.policy.consult(Asked {
            site,
            agent,
            call,
            outcome,
            said,
        });
        let settles = matches!(
            site,
            crate::site::Site::PostTool | crate::site::Site::SubagentReturn
        );
        if settles && let Some(what) = ports.policy.owes(agent) {
            shown.push(View::Owes { agent, what });
        }
        let refused =
            site == crate::site::Site::PreTool && wayout::refuses(verdict.decision.word());
        self.push(Event::Verdict {
            agent,
            site,
            consult,
            call: call.map(|asked| asked.id),
            verdict,
        });
        if refused && let Some(held) = call {
            self.way_out(agent, held, ports);
        }
        if site == crate::site::Site::PostTool
            && let Some(held) = call
        {
            self.offered(agent, held, ports);
        }
    }

    /// What is said of a child's tree: to the operator now, to the child with
    /// its first result.
    fn grow(
        &mut self,
        agent: crate::id::AgentId,
        number: u64,
        ports: &mut Ports<'_>,
        shown: &mut Vec<View>,
    ) {
        let said = ports.tools.grow(agent, number);
        shown.extend(said.operator.map(|text| View::Notice { agent, text }));
        if let Some(text) = said.child {
            self.notes.insert(agent, text);
        }
    }

    fn carry_out(&mut self, command: Command, ports: &mut Ports<'_>, shown: &mut Vec<View>) {
        match command {
            Command::Show(view) => {
                if let View::AgentAdded { agent, name, .. } = &view {
                    ports.policy.started(*agent, name);
                }
                hosted(&view, ports.tools);
                journal_end(&view, ports);
                shown.push(view);
            }
            Command::Release(release) => self.released(release, ports, shown),
            // The releases of the step were carried out first, so the
            // journal holds every one of them now.
            Command::Count { agent } => self.count(agent, ports),
            Command::Loaded { agent, skill } => self.loaded(agent, &skill, ports, shown),
            Command::Consult {
                agent,
                site,
                consult,
                call,
                outcome,
                said,
                ..
            } => {
                let said = said.as_deref();
                let asked = (site, agent, call.as_ref(), outcome.as_ref(), said);
                self.consulted(asked, consult, ports, shown);
            }
            Command::Use { agent, choice } => ports.model.choose(agent, &choice),
            Command::Cut {
                agent,
                keep,
                owed,
                summary,
            } => {
                let cut = ports.model.cut(agent, keep, owed, summary.as_deref());
                ports.tools.forgot();
                self.push(Event::Cut { agent, cut });
            }
            Command::Weigh { agent } => {
                let weight = ports.model.weigh(agent);
                self.push(Event::Weighed { agent, weight });
            }
            Command::Digest { agent, keep, words } => self.digest = Some((agent, keep, words)),
            Command::Rewind {
                agent,
                keep,
                passed,
            } => {
                let done = ports.model.rewind(agent, passed);
                ports.tools.forgot();
                self.push(Event::Rewound { agent, keep, done });
            }
            Command::Tree { agent, number } => self.grow(agent, number, ports, shown),
            Command::HeldIn => ports.tools.held_in(),
            Command::Work(folders) => ports.tools.work(&folders),
            Command::Seal { agent } => {
                let note = ports.tools.seal(agent);
                self.push(Event::Sealed { agent, note });
            }
            Command::Request { agent, released } => self.request(agent, released, ports, shown),
            // The edge shows the box and answers with an event (#551).
            Command::Ask { .. } => {}
            Command::Settle { about, label } => {
                let text = ports.policy.settle(&about, &label);
                if !text.is_empty() {
                    self.push(Event::Settled { text });
                }
            }
            Command::Dispatch { permit } => {
                // What it holds is read again as it starts.
                self.runs.push_back(permit.call().clone());
            }
            Command::Cancel { call } if self.waits(&call) => {}
            Command::Cancel { call } => {
                if let Some(tool) = ports.tools.find(&call.tool) {
                    tool.cancel(&call);
                }
            }
        }
    }

    /// Whether `call` was let go and has not started. It then never does,
    /// and has no intent on record.
    fn waits(&mut self, call: &Call) -> bool {
        let before = self.runs.len();
        self.runs.retain(|waiting| waiting.id != call.id);
        let waited = self.runs.len() < before;
        if waited {
            self.push(Event::ToolReturned {
                call: call.id,
                outcome: failed("not run: it was stopped before it started".into()),
            });
        }
        waited
    }

    fn run(
        &mut self,
        (call, allowed): (&Call, &Allowed),
        engine: &mut Engine,
        ports: &mut Ports<'_>,
        aside: Option<&mut Aside<'_>>,
    ) {
        // No call runs before its intent is durable (#470,
        // `spec/HarnessJournal.tla`, mutant DispatchFirst).
        if let Some(journal) = ports.journal.as_deref_mut()
            && let Err(why) = journal.intent(call, allowed)
        {
            let text = format!("not run: its intent could not be journaled: {why}");
            self.push(Event::ToolReturned {
                call: call.id,
                outcome: failed(text),
            });
            return;
        }
        let tools = ports.tools;
        let mut outcome = match tools.find(&call.tool) {
            // A tool whose declared kind is not the call's kind does not run.
            Some(tool) if tool.kind() == call.kind => {
                self.ran((tool, call, allowed), engine, ports, aside)
            }
            Some(_) | None => missing(call),
        };
        if let Some(note) = self.notes.remove(&call.agent) {
            outcome.text = format!("note: {note}\n{}", outcome.text);
        }
        self.push(Event::ToolReturned {
            call: call.id,
            outcome,
        });
    }
}

#[cfg(test)]
mod tests;
