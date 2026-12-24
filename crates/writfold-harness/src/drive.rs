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
    tool::{Call, Coverage, Outcome, Receipt, Rights, Status},
};
use std::collections::VecDeque;

mod aside;
mod journaled;
mod replies;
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
    runs: VecDeque<(Call, bool, Rights)>,
    /// A call about a task, its fact with the engine; and one the engine has
    /// answered, which runs next.
    asking: Option<Call>,
    answered: Option<Call>,
    /// What an event applied beside running work asked for (`aside`).
    held: Vec<Command>,
    /// The last time sampled that the engine was not given.
    clock: Option<u64>,
}

fn missing(call: &Call) -> Outcome {
    failed(format!("no tool named {}", call.tool))
}

/// A call that did not run, and why.
fn failed(text: String) -> Outcome {
    Outcome {
        did: Vec::new(),
        status: Status::Error,
        text,
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Unknown,
            lines: None,
        },
    }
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
        let task = self.asking.is_some() || self.answered.is_some();
        !self.queue.is_empty() || !self.runs.is_empty() || task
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
        for command in std::mem::take(&mut self.held) {
            self.carry_out(command, engine, ports, &mut shown);
        }
        for fact in ports.tools.task_facts() {
            self.push(Event::Task(Box::new(fact)));
        }
        let stopped = matches!(self.queue.front(), Some(Event::Interrupt { .. }));
        if !stopped && let Some(call) = self.answered.take() {
            self.answer(&call, engine, ports, aside);
            return Some(shown);
        }
        if !stopped
            && self.asking.is_none()
            && let Some((call, cleared, rights)) = self.runs.pop_front()
        {
            self.run((&call, cleared, rights), engine, ports, aside);
            return Some(shown);
        }
        let Some(event) = self.queue.pop_front() else {
            // The engine said nothing of the call: it no longer runs.
            if self.asking.take().is_some() {
                return Some(shown);
            }
            let asked = if self.digest.is_some() {
                self.ask_digest(engine, ports, aside)
            } else {
                self.ask_model(engine, ports, aside)
            };
            return (asked || !shown.is_empty()).then_some(shown);
        };
        self.note(&event, ports.journal.as_deref_mut(), &mut shown);
        for command in engine.step(event) {
            self.carry_out(command, engine, ports, &mut shown);
        }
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
        let refused = site == crate::site::Site::PreTool && wayout::refuses(verdict.decision);
        // Before the verdict: the box it may raise names what was foreseen.
        let before = call.filter(|_| site == crate::site::Site::PreTool);
        if let Some(fact) = before.and_then(|call| ports.tools.task_foreseen(call)) {
            self.push(Event::Task(Box::new(fact)));
        }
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

    fn carry_out(
        &mut self,
        command: Command,
        engine: &Engine,
        ports: &mut Ports<'_>,
        shown: &mut Vec<View>,
    ) {
        match command {
            Command::Show(view) => {
                if let View::AgentAdded { agent, name, .. } = &view {
                    ports.policy.started(*agent, name);
                }
                shown.push(view);
            }
            Command::Release(release) => self.released(release, ports, shown),
            // The releases of the step were carried out first, so the
            // journal holds every one of them now.
            Command::Count { agent } => self.count(agent, ports),
            Command::Task(order) => self.task(&order, ports, shown),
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
                // The facts of a turn's end name the tasks that run, and so
                // does what a stop would owe after a call (#989).
                use crate::site::Site;
                if matches!(site, Site::Stop | Site::PostTool | Site::SubagentReturn) {
                    ports.policy.running(agent, &engine.running_tasks(agent));
                }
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
                self.push(Event::Rewound { agent, keep, done });
            }
            Command::Tree { agent, number } => ports.tools.grow(agent, number),
            Command::Seal { agent } => {
                let note = ports.tools.seal(agent);
                self.push(Event::Sealed { agent, note });
            }
            Command::Request { agent, released } => self.requests.push((agent, released)),
            // The edge shows the box and answers with an event (#551).
            Command::Ask { .. } => {}
            Command::Settle { about, label } => {
                let text = ports.policy.settle(&about, &label);
                if !text.is_empty() {
                    self.push(Event::Settled { text });
                }
            }
            Command::Dispatch { permit } => {
                let run = (permit.call().clone(), permit.cleared(), permit.rights());
                self.runs.push_back(run);
            }
            Command::Cancel { call } if self.waits(&call) => {}
            Command::Cancel { call } => {
                self.forget_answer(&call);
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
        self.runs.retain(|(waiting, ..)| waiting.id != call.id);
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
        (call, cleared, rights): (&Call, bool, Rights),
        engine: &mut Engine,
        ports: &mut Ports<'_>,
        aside: Option<&mut Aside<'_>>,
    ) {
        // No call runs before its intent is durable (#470,
        // `spec/HarnessJournal.tla`, mutant DispatchFirst).
        if let Some(journal) = ports.journal.as_deref_mut()
            && let Err(why) = journal.intent(call)
        {
            let text = format!("not run: its intent could not be journaled: {why}");
            self.push(Event::ToolReturned {
                call: call.id,
                outcome: failed(text),
            });
            return;
        }
        let tools = ports.tools;
        match tools.task_fact(call, rights) {
            Some(Ok(fact)) => {
                self.asking = Some(call.clone());
                self.push(Event::Task(Box::new(fact)));
                return;
            }
            Some(Err(text)) => {
                self.push(Event::ToolReturned {
                    call: call.id,
                    outcome: failed(text),
                });
                return;
            }
            None => {}
        }
        let outcome = match tools.find(&call.tool) {
            // A tool whose declared kind is not the call's kind does not run.
            Some(tool) if tool.kind() == call.kind => {
                tool.rights(call, rights);
                if cleared {
                    tool.approve(call);
                }
                self.ran((tool, call), engine, ports, aside)
            }
            Some(_) | None => missing(call),
        };
        self.push(Event::ToolReturned {
            call: call.id,
            outcome,
        });
    }
}

#[cfg(test)]
mod tests;
