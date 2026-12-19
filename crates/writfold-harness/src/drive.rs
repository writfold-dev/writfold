//! A single-threaded driver: it carries out the engine's commands with
//! the given ports and feeds what happened back as events.
//!
//! Tests and the mock demo use it as is. The interactive edge does the
//! same work across threads, with [`crate::intake::Intake`] in front of
//! the engine; the engine cannot tell the difference.
use crate::{
    engine::Engine,
    event::{Command, Event, View, Wanted},
    port::{Asked, Journal, Model, ModelStep, Policy, Tools},
    tool::{Call, Coverage, Outcome, Receipt, Status},
};
use std::collections::VecDeque;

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
        !self.queue.is_empty()
    }

    pub fn idle(&self) -> bool {
        self.queue.is_empty() && self.requests.is_empty()
    }

    /// Apply one waiting event. `None` when nothing waits.
    pub fn pump(&mut self, engine: &mut Engine, ports: &mut Ports<'_>) -> Option<Vec<View>> {
        let Some(event) = self.queue.pop_front() else {
            return self.ask_model(ports);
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

    /// Put every waiting request to the model together, and queue what it
    /// said, agent by agent, in the order the requests were made. `None`
    /// when none waits.
    fn ask_model(&mut self, ports: &mut Ports<'_>) -> Option<Vec<View>> {
        if self.requests.is_empty() {
            return None;
        }
        let requests = std::mem::take(&mut self.requests);
        let replies = ports.model.next_many(&requests);
        for ((agent, _), steps) in requests.iter().zip(replies) {
            self.replied(*agent, steps);
        }
        Some(Vec::new())
    }

    /// One response of the model, as events.
    fn replied(&mut self, agent: crate::id::AgentId, steps: Vec<ModelStep>) {
        // A failed response runs no call; the calls of one
        // response are one step, in the order written (#523).
        let failed = steps
            .iter()
            .any(|step| matches!(step, ModelStep::Failed(_)));
        let mut wanted = Vec::new();
        let mut at = None;
        for step in steps {
            match step {
                ModelStep::Call {
                    tool,
                    kind,
                    subject,
                    args,
                } if !failed => {
                    at.get_or_insert(self.queue.len());
                    wanted.push(Wanted {
                        tool,
                        kind,
                        subject,
                        args,
                    });
                }
                ModelStep::Call { .. } => {}
                ModelStep::Text(text) => self.push(Event::ModelText { agent, text }),
                ModelStep::Usage(tokens) => self.push(Event::ModelUsage { agent, tokens }),
                ModelStep::Failed(reason) => self.push(Event::ModelFailed { agent, reason }),
                ModelStep::Done => self.push(Event::ModelDone { agent }),
            }
        }
        if let Some(at) = at {
            self.queue.insert(
                at,
                Event::ModelCalls {
                    agent,
                    calls: wanted,
                },
            );
        }
    }

    /// Cut the agent's conversation (#457) and say how it went.
    fn cut(
        &mut self,
        agent: crate::id::AgentId,
        (keep, owed): (usize, usize),
        ports: &mut Ports<'_>,
    ) {
        let cut = ports.model.cut(agent, keep, owed);
        self.push(Event::Cut { agent, cut });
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
        self.push(Event::Verdict {
            agent,
            site,
            consult,
            call: call.map(|asked| asked.id),
            verdict,
        });
    }

    fn carry_out(&mut self, command: Command, ports: &mut Ports<'_>, shown: &mut Vec<View>) {
        match command {
            Command::Show(view) => shown.push(view),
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
            Command::Cut { agent, keep, owed } => self.cut(agent, (keep, owed), ports),
            Command::Tree { agent, number } => ports.tools.grow(agent, number),
            Command::Seal { agent } => {
                let note = ports.tools.seal(agent);
                self.push(Event::Sealed { agent, note });
            }
            Command::Request { agent, released } => self.requests.push((agent, released)),
            // The edge shows the box and answers with an event (#551).
            Command::Ask { .. } => {}
            Command::Dispatch { permit } => self.run(permit.call(), permit.cleared(), ports),
            Command::Cancel { call } => {
                if let Some(tool) = ports.tools.find(&call.tool) {
                    tool.cancel(&call);
                }
            }
        }
    }

    /// A call was released: its line is written, or kept here with no journal.
    fn released(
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

    /// A skill was put in a child's context: the policy records it as the
    /// child's own load.
    fn loaded(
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

    /// A child ended: what the released lines say of it goes back as an event.
    fn count(&mut self, agent: crate::id::AgentId, ports: &Ports<'_>) {
        let tally = match ports.journal.as_deref() {
            Some(journal) => journal.counts(agent),
            None => crate::engine::report::fold(&self.unjournaled, agent),
        };
        self.push(Event::Counted { agent, tally });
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
}
