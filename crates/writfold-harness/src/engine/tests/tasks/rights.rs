//! A command left running has the rights of a foreground `run` (#1202).
use super::{Outside, Rng, answer, run_call, send};
use crate::engine::Engine;
use crate::event::{Bounds, Event, TaskFact, TaskOrder, Wanted, Why};
use crate::id::AgentId;
use crate::tool::{Coverage, Kind, Outcome, Receipt, Status};
use writfold_core::native::run::Barred;
use writfold_core::native::task::Refusal;

fn done() -> Outcome {
    Outcome {
        did: Vec::new(),
        status: Status::Ok,
        text: "done".into(),
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Whole,
            lines: None,
        },
    }
}

/// What the engine decides of a command `agent` asks to leave running.
fn left_running(
    engine: &mut Engine,
    outside: &mut Outside,
    agent: AgentId,
    args: &str,
) -> TaskOrder {
    let mut run = run_call(Kind::Shell, &mut Rng(1));
    run.args = args.into();
    outside.running.clear();
    let calls = vec![run];
    send(engine, outside, Event::ModelCalls { agent, calls });
    answer(engine, outside);
    let call = outside.running[0];
    outside.orders.clear();
    let fact = TaskFact::Start {
        call,
        contained: true,
        ignored: vec!["target".into()],
        bounds: Bounds::default(),
    };
    send(engine, outside, Event::Task(Box::new(fact)));
    let outcome = done();
    send(engine, outside, Event::ToolReturned { call, outcome });
    answer(engine, outside);
    outside.orders[0].clone()
}

/// A command left running has the rights of a foreground `run` (#1202): a
/// child that was given no write starts none that writes.
#[test]
fn a_child_without_write_cannot_leave_a_command_running_that_writes() {
    let (mut engine, commands) = Engine::new();
    let mut outside = Outside::default();
    outside.heard(&commands);
    let prompt = Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
    };
    send(&mut engine, &mut outside, prompt);
    answer(&mut engine, &mut outside);
    let spawn = run_call(Kind::Spawn, &mut Rng(1));
    let mut spawn = Wanted {
        args: "{}".into(),
        ..spawn
    };
    spawn.subject = "look".into();
    let calls = vec![spawn];
    send(
        &mut engine,
        &mut outside,
        Event::ModelCalls {
            agent: AgentId::MAIN,
            calls,
        },
    );
    // The spawn's sites, then the child's own.
    while !outside.consults.is_empty() {
        answer(&mut engine, &mut outside);
    }
    let child = (engine.agents().into_iter())
        .find(|agent| *agent != AgentId::MAIN)
        .expect("a child");
    let writes = left_running(
        &mut engine,
        &mut outside,
        child,
        r#"{"background":true,"write":true,"why":"test"}"#,
    );
    let barred = Why::Start(Refusal::Run(Barred::Write));
    assert!(
        matches!(&writes, TaskOrder::Refused { why, .. } if *why == barred),
        "{writes:?}"
    );
    let reads = left_running(&mut engine, &mut outside, child, r#"{"background":true}"#);
    assert!(matches!(reads, TaskOrder::Start { .. }), "{reads:?}");
}
