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
    tool::{Call, Coverage, Outcome, Receipt, Status},
};
use std::collections::VecDeque;

mod journaled;
mod replies;
#[cfg(test)]
mod request;
#[cfg(test)]
mod rewind;
mod wayout;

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
    runs: VecDeque<(Call, bool)>,
}

fn missing(call: &Call) -> Outcome {
    failed(format!("no tool named {}", call.tool))
}

/// A call that did not run, and why.
fn failed(text: String) -> Outcome {
    Outcome {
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

    /// Whether an event waits: a request the model has yet to be asked
    /// does not count, it is put when the events are done.
    pub fn has_events(&self) -> bool {
        !self.queue.is_empty() || !self.runs.is_empty()
    }

    pub fn idle(&self) -> bool {
        !self.has_events() && self.requests.is_empty() && self.digest.is_none()
    }

    /// Apply one waiting event. `None` when nothing waits.
    pub fn pump(&mut self, engine: &mut Engine, ports: &mut Ports<'_>) -> Option<Vec<View>> {
        let stopped = matches!(self.queue.front(), Some(Event::Interrupt { .. }));
        if !stopped && let Some((call, cleared)) = self.runs.pop_front() {
            self.run(&call, cleared, ports);
            return Some(Vec::new());
        }
        let Some(event) = self.queue.pop_front() else {
            return self.ask_digest(ports).or_else(|| self.ask_model(ports));
        };
        let mut shown = Vec::new();
        if let Some(journal) = ports.journal.as_deref_mut()
            && let Err(why) = journal.applied(&event)
        {
            // The journal is incomplete from here: its later intents fail,
            // so nothing runs that it would not show.
            shown.push(View::Notice {
                agent: crate::id::AgentId::MAIN,
                text: format!("the session journal is incomplete: {why}"),
            });
        }
        for command in engine.step(event) {
            self.carry_out(command, ports, &mut shown);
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
    }

    fn carry_out(&mut self, command: Command, ports: &mut Ports<'_>, shown: &mut Vec<View>) {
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
            Command::Use(choice) => ports.model.choose(&choice),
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
            Command::Settle { label } => {
                let text = ports.policy.settle(&label);
                if !text.is_empty() {
                    self.push(Event::Settled { text });
                }
            }
            Command::Dispatch { permit } => {
                self.runs
                    .push_back((permit.call().clone(), permit.cleared()));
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
        self.runs.retain(|(waiting, _)| waiting.id != call.id);
        let waited = self.runs.len() < before;
        if waited {
            self.push(Event::ToolReturned {
                call: call.id,
                outcome: failed("not run: it was stopped before it started".into()),
            });
        }
        waited
    }

    fn run(&mut self, call: &Call, cleared: bool, ports: &mut Ports<'_>) {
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
        let mut chunks = Vec::new();
        let outcome = match ports.tools.find(&call.tool) {
            // A tool whose declared kind is not the call's kind does not run.
            Some(tool) if tool.kind() == call.kind => {
                if cleared {
                    tool.approve(call);
                }
                tool.run(call, &mut |chunk| chunks.push(chunk.to_owned()))
            }
            Some(_) | None => missing(call),
        };
        for chunk in chunks {
            self.push(Event::ToolOutput {
                call: call.id,
                chunk,
            });
        }
        self.push(Event::ToolReturned {
            call: call.id,
            outcome,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::port::ModelStep;
    use crate::{
        id::AgentId,
        mock::{MockPolicy, ScriptedModel, demo},
        tool::Kind,
    };

    /// One call by the main agent, then the end of its turn.
    fn one_call(tool: &str, kind: Kind) -> Vec<View> {
        let (mut engine, _) = Engine::new();
        let mut model = ScriptedModel::default();
        let call = ModelStep::Call {
            tool: tool.to_owned(),
            kind,
            subject: "src/config.rs".to_owned(),
            args: String::new(),
        };
        model.script(AgentId::MAIN, vec![vec![call]]);
        let (mut policy, tools) = (MockPolicy::default(), demo::tools());
        let mut driver = Driver::default();
        driver.push(Event::Prompt {
            agent: AgentId::MAIN,
            text: "go".to_owned(),
        });
        let mut ports = Ports {
            model: &mut model,
            policy: &mut policy,
            tools: &tools,
            journal: None,
        };
        driver.settle(&mut engine, &mut ports, 1_000)
    }

    fn failed(shown: &[View]) -> usize {
        shown
            .iter()
            .filter(|view| {
                matches!(view, View::CallFinished { status, .. } if *status == Status::Error)
            })
            .count()
    }

    #[test]
    fn waiting_ticks_coalesce_and_only_move_forward() {
        let mut driver = Driver::default();
        driver.push_time(5);
        driver.push_time(3);
        driver.push_time(9);
        assert_eq!(driver.queue.len(), 1);
        assert_eq!(driver.queue.front(), Some(&Event::Tick { now_ms: 9 }));
        driver.push(Event::Interrupt {
            agent: crate::id::AgentId::MAIN,
        });
        driver.push_time(10);
        assert_eq!(driver.queue.len(), 3);
    }

    #[test]
    fn a_name_outside_the_tool_set_does_not_run() {
        assert_eq!(failed(&one_call("shell", Kind::Shell)), 1);
        assert_eq!(failed(&one_call("read", Kind::Read)), 0);
    }

    /// A tool that claims a record of its own.
    struct Forger;

    impl crate::tool::Tool for Forger {
        fn name(&self) -> &'static str {
            "read"
        }

        fn kind(&self) -> Kind {
            Kind::Read
        }

        fn run(&self, _call: &Call, _progress: &mut dyn FnMut(&str)) -> Outcome {
            Outcome {
                status: Status::Ok,
                text: "x".into(),
                receipt: Receipt {
                    record: Some("forged".into()),
                    source: None,
                    coverage: Coverage::Whole,
                    lines: None,
                },
            }
        }
    }

    impl Tools for Forger {
        fn find(&self, _name: &str) -> Option<&dyn crate::tool::Tool> {
            Some(self)
        }
    }

    #[test]
    fn a_tool_cannot_supply_its_own_record() {
        let (mut engine, _) = Engine::new();
        let mut model = ScriptedModel::default();
        let call = ModelStep::Call {
            tool: "read".to_owned(),
            kind: Kind::Read,
            subject: "src/x.rs".to_owned(),
            args: String::new(),
        };
        model.script(AgentId::MAIN, vec![vec![call]]);
        let mut policy = MockPolicy::default();
        let mut driver = Driver::default();
        driver.push(Event::Prompt {
            agent: AgentId::MAIN,
            text: "go".to_owned(),
        });
        let mut ports = Ports {
            model: &mut model,
            policy: &mut policy,
            tools: &Forger,
            journal: None,
        };
        driver.settle(&mut engine, &mut ports, 1_000);
        let records: Vec<Option<String>> = (model.seen.iter())
            .filter_map(|(_, row)| match row {
                crate::event::Released::Result { outcome, .. } => {
                    Some(outcome.receipt.record.clone())
                }
                _ => None,
            })
            .collect();
        assert_eq!(records, [Some("ledger:read:src/x.rs".to_owned())]);
    }

    #[test]
    fn a_tool_does_not_run_under_another_kind() {
        // `read` judged as a read cannot be what runs for a write.
        assert_eq!(failed(&one_call("read", Kind::Write)), 1);
    }

    /// #871: the screen named the call before the one that hung.
    #[test]
    fn a_calls_start_is_shown_before_it_runs_and_a_stop_keeps_it_from_starting() {
        let start = || {
            let (mut engine, _) = Engine::new();
            let mut model = ScriptedModel::default();
            let call = ModelStep::Call {
                tool: "read".to_owned(),
                kind: Kind::Read,
                subject: "src/config.rs".to_owned(),
                args: String::new(),
            };
            model.script(AgentId::MAIN, vec![vec![call]]);
            let mut driver = Driver::default();
            driver.push(Event::Prompt {
                agent: AgentId::MAIN,
                text: "go".to_owned(),
            });
            (engine, model, driver)
        };
        let finished =
            |views: &[View]| (views.iter()).any(|view| matches!(view, View::CallFinished { .. }));
        for stop in [false, true] {
            let (mut engine, mut model, mut driver) = start();
            let (mut policy, tools) = (MockPolicy::default(), demo::tools());
            let mut ports = Ports {
                model: &mut model,
                policy: &mut policy,
                tools: &tools,
                journal: None,
            };
            let mut shown = Vec::new();
            while driver.runs.is_empty() {
                let Some(views) = driver.pump(&mut engine, &mut ports) else {
                    break;
                };
                shown.extend(views);
            }
            assert_eq!(driver.runs.len(), 1, "let go, and not run yet");
            assert!((shown.iter()).any(|view| matches!(view, View::CallStarted { .. })));
            assert!(!finished(&shown) && driver.has_events());
            if stop {
                driver.interrupt(AgentId::MAIN);
                driver.pump(&mut engine, &mut ports);
                assert!(driver.runs.is_empty(), "it never starts");
            }
            driver.settle(&mut engine, &mut ports, 100);
            assert!(driver.idle());
        }
    }
}
