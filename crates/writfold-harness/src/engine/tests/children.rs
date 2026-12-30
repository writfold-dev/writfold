//! Children and the turn that asked for them (#478): an interrupted
//! parent takes its children with it, at any depth, and a child's late
//! result is never released.
use super::{asked, must, prompted};
use crate::engine::{Engine, STOPPED_READ};
use crate::event::{Command, Event, View};
use crate::id::{AgentId, CallId, Consult};
use crate::site::{Site, Verdict};
use crate::tool::{Coverage, Kind, Outcome, Receipt, Status};
use crate::turn::{Ended, Phase};

pub(super) fn pass(agent: AgentId, site: Site, consult: Consult, call: Option<CallId>) -> Event {
    Event::Verdict {
        agent,
        site,
        consult,
        call,
        verdict: Verdict::pass(),
    }
}

pub(super) fn wants(agent: AgentId, tool: &str, kind: Kind, subject: &str) -> Event {
    Event::ModelCall {
        agent,
        tool: tool.into(),
        kind,
        subject: subject.into(),
        args: "task".into(),
    }
}

/// `parent` spawns a child, whose prompt passes: the child, with its
/// model request in flight.
pub(super) fn spawned(engine: &mut Engine, parent: AgentId, call: CallId) -> AgentId {
    let judged = must(
        asked(&engine.step(wants(parent, "spawn", Kind::Spawn, "worker"))),
        "the spawn was not judged",
    );
    let started = engine.step(pass(parent, Site::SubagentStart, judged, Some(call)));
    let child = started.iter().find_map(|command| match command {
        Command::Show(View::AgentAdded { agent, .. }) => Some(*agent),
        _ => None,
    });
    assert!(child.is_some(), "no child was added: {started:?}");
    let child = child.unwrap_or(AgentId::MAIN);
    let opening = must(asked(&started), "the child's prompt was not judged");
    engine.step(pass(child, Site::PromptSubmit, opening, None));
    assert_eq!(engine.phase(child), Some(Phase::Model));
    child
}

fn interrupted(commands: &[Command]) -> Vec<AgentId> {
    (commands.iter())
        .filter_map(|command| match command {
            Command::Show(View::TurnEnded {
                agent,
                how: Ended::Interrupted,
            }) => Some(*agent),
            _ => None,
        })
        .collect()
}

#[test]
fn an_interrupted_parent_ends_its_children_at_every_depth() {
    let (mut engine, _) = Engine::new();
    let main = AgentId::MAIN;
    let opening = must(prompted(&mut engine), "the prompt was not judged");
    engine.step(pass(main, Site::PromptSubmit, opening, None));
    let child = spawned(&mut engine, main, CallId(1));
    let grandchild = spawned(&mut engine, child, CallId(2));
    // The grandchild has a command running.
    let judged = must(
        asked(&engine.step(wants(grandchild, "run", Kind::Shell, "cargo test"))),
        "the command was not judged",
    );
    let running = CallId(3);
    engine.step(pass(grandchild, Site::PreTool, judged, Some(running)));
    assert_eq!(engine.phase(grandchild), Some(Phase::Running(running)));

    let stopped = engine.step(Event::Interrupt { agent: main });
    let mut ended = interrupted(&stopped);
    ended.sort();
    assert_eq!(ended, [main, child, grandchild]);
    for agent in [main, child, grandchild] {
        assert_eq!(engine.phase(agent), Some(Phase::Idle));
    }
    // Every call that was running closes: the two spawns and the command,
    // none of which could write (#972).
    let closed = (stopped.iter())
        .filter(|command| {
            matches!(command, Command::Show(View::CallFinished { trailer, .. }) if trailer == STOPPED_READ)
        })
        .count();
    assert_eq!(closed, 3, "{stopped:?}");
    // No request follows for anyone, and the command's late result is
    // kept, never released.
    let late = engine.step(Event::ToolReturned {
        call: running,
        outcome: Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: Status::Ok,
            text: "ok".into(),
            receipt: Receipt {
                record: None,
                source: None,
                coverage: Coverage::Unknown,
                lines: None,
            },
        },
    });
    for commands in [&stopped, &late] {
        assert!(
            !(commands.iter())
                .any(|c| matches!(c, Command::Request { .. } | Command::Consult { .. })),
            "{commands:?}"
        );
    }
}

#[test]
fn interrupting_a_child_returns_an_error_to_its_parent_and_spares_its_siblings_turn() {
    let (mut engine, _) = Engine::new();
    let main = AgentId::MAIN;
    let opening = must(prompted(&mut engine), "the prompt was not judged");
    engine.step(pass(main, Site::PromptSubmit, opening, None));
    let child = spawned(&mut engine, main, CallId(1));
    let stopped = engine.step(Event::Interrupt { agent: child });
    assert_eq!(interrupted(&stopped), [child]);
    // The parent's spawn call returned and is at subagent-return.
    assert!(
        matches!(engine.phase(main), Some(Phase::Settling(CallId(1), _))),
        "{:?}",
        engine.phase(main)
    );
    assert!(stopped.iter().any(|command| matches!(
        command,
        Command::Consult {
            site: Site::SubagentReturn,
            outcome: Some(Outcome {
                status: Status::Error,
                ..
            }),
            ..
        }
    )));
}

/// The owner index answers as the scan of every agent did (#532), for the
/// running call, the spawn calls waiting, finished ones and ones that never
/// existed.
#[test]
fn the_index_of_running_calls_answers_as_the_scan_does() {
    let (mut engine, _) = Engine::with_limits(10_000, 100, 8);
    let main = AgentId::MAIN;
    let opening = must(prompted(&mut engine), "the prompt was not judged");
    engine.step(pass(main, Site::PromptSubmit, opening, None));
    let child = spawned(&mut engine, main, CallId(1));
    let grandchild = spawned(&mut engine, child, CallId(2));
    let judged = must(
        asked(&engine.step(wants(grandchild, "run", Kind::Shell, "cargo test"))),
        "the command was not judged",
    );
    let running = [CallId(3)];
    engine.step(pass(grandchild, Site::PreTool, judged, Some(running[0])));
    // The scan the owner index replaced: every agent, in order.
    let scan = |engine: &Engine, call: CallId| {
        (engine.agents().into_iter()).find_map(|id| engine.running_at(id, call))
    };
    let check = |engine: &Engine| {
        for call in 0..8 {
            let call = CallId(call);
            let indexed = engine
                .owners
                .get(&call)
                .and_then(|id| engine.running_at(*id, call));
            assert_eq!(indexed, scan(engine, call), "call {}", call.0);
        }
    };
    check(&engine);
    assert!(running.iter().all(|c| scan(&engine, *c).is_some()));
    // One returns; the index and the scan still agree, and say none.
    engine.step(Event::ToolReturned {
        call: running[0],
        outcome: super::batch::ok("done"),
    });
    check(&engine);
}
