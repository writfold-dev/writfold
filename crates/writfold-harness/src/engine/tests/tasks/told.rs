//! An end a result says is told when that result is released to the owner,
//! and not when the host has made it (#989).
use super::*;

/// A session with task 1 running, started by a call that has returned, and
/// the owner's next calls asked for.
pub(super) struct Waiting {
    pub(super) engine: Engine,
    pub(super) outside: Outside,
}

pub(super) fn outcome(text: &str) -> Outcome {
    Outcome {
        did: Vec::new(),
        status: Status::Ok,
        text: text.into(),
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Unknown,
            lines: None,
        },
    }
}

impl Waiting {
    pub(super) fn send(&mut self, event: Event) -> Vec<Command> {
        let commands = self.engine.step(event);
        self.outside.heard(&commands);
        commands
    }

    pub(super) fn fact(&mut self, fact: TaskFact) -> Vec<Command> {
        self.send(Event::Task(Box::new(fact)))
    }

    pub(super) fn pass(&mut self) -> Vec<Command> {
        let mut commands = Vec::new();
        for (agent, site, consult, call) in std::mem::take(&mut self.outside.consults) {
            commands.extend(self.send(Event::Verdict {
                agent,
                site,
                consult,
                call,
                verdict: Verdict::pass(),
            }));
        }
        commands
    }

    /// The model asks for `calls`, which are let go.
    pub(super) fn calls(&mut self, calls: Vec<Wanted>) -> Vec<CallId> {
        self.outside.running.clear();
        let agent = AgentId::MAIN;
        self.send(Event::ModelCalls { agent, calls });
        self.pass();
        self.outside.running.clone()
    }

    pub(super) fn returned(&mut self, call: CallId) -> Vec<Command> {
        let outcome = outcome("ended: exit 0");
        let mut commands = self.send(Event::ToolReturned { call, outcome });
        commands.extend(self.pass());
        commands
    }
}

pub(super) fn waiting() -> Waiting {
    let (engine, commands) = Engine::new();
    let mut outside = Outside::default();
    outside.heard(&commands);
    let mut at = Waiting { engine, outside };
    at.send(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
    });
    at.pass();
    let mut run = run_call(Kind::Shell, &mut Rng(1));
    run.args = r#"{"background":true}"#.into();
    let call = at.calls(vec![run])[0];
    at.fact(TaskFact::Start {
        call,
        contained: true,
        ignored: Vec::new(),
        bounds: Bounds::default(),
    });
    at.returned(call);
    at.fact(TaskFact::Exited {
        id: 1,
        code: 0,
        whole: true,
        ran_s: 1,
        lines: 1,
    });
    at
}

/// Whether `commands` release `call`'s result.
fn released(commands: &[Command], call: CallId) -> bool {
    commands.iter().any(
        |command| matches!(command, Command::Release(one) if one.call == call && matches!(one.how, crate::engine::report::How::Result(_))),
    )
}

#[test]
fn a_wait_that_says_the_end_tells_it_only_when_its_result_is_released() {
    let mut at = waiting();
    let wait = run_call(Kind::Read, &mut Rng(2));
    let call = at.calls(vec![wait])[0];
    at.fact(TaskFact::Heard { call, id: 1 });
    assert!(!at.engine.tasks()[0].task.told, "told when it was made");
    let out = at.returned(call);
    assert!(released(&out, call));
    assert!(at.engine.tasks()[0].task.told);

    // Cut off before the result came back.
    let mut at = waiting();
    let call = at.calls(vec![run_call(Kind::Read, &mut Rng(2))])[0];
    at.fact(TaskFact::Heard { call, id: 1 });
    at.send(Event::Interrupt {
        agent: AgentId::MAIN,
    });
    assert!(!at.engine.tasks()[0].task.told, "a cut call told its agent");
}

/// Its result is back and held behind an earlier call of the same step: the
/// end is told exactly if the interrupt still releases it.
#[test]
fn a_result_held_behind_an_earlier_call_tells_only_if_it_is_released() {
    let mut at = waiting();
    let calls = vec![
        run_call(Kind::Read, &mut Rng(3)),
        run_call(Kind::Read, &mut Rng(2)),
    ];
    let running = at.calls(calls);
    let call = running[1];
    at.fact(TaskFact::Heard { call, id: 1 });
    let mut out = at.returned(call);
    assert!(!released(&out, call), "released before the first call");
    assert!(!at.engine.tasks()[0].task.told);
    out = at.send(Event::Interrupt {
        agent: AgentId::MAIN,
    });
    assert_eq!(at.engine.tasks()[0].task.told, released(&out, call));
}
