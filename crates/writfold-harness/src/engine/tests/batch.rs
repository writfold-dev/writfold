//! Several calls in one model step (#523) and budgets for children (#525),
//! seen through the engine: it decides only what the kernels answer.
use super::children::{pass, spawned};
use super::{must, prompted};
use crate::engine::{Engine, ROOT_FUEL};
use crate::event::{Command, Event, Released, View, Wanted};
use crate::id::{AgentId, CallId, Consult};
use crate::site::Site;
use crate::tool::{Coverage, Kind, Outcome, Receipt, Status};
use crate::turn::Phase;
use writfold_core::native::budget::{DEFAULT_FUEL, DEFAULT_LIVE};

mod scale;

pub(super) fn want(tool: &str, kind: Kind, subject: &str) -> Wanted {
    Wanted {
        wants: None,
        unread: false,
        net: false,
        shows: Vec::new(),
        commit: None,
        tool: tool.into(),
        kind,
        subject: subject.into(),
        args: format!("task of {subject}"),
    }
}

pub(super) fn ok(text: &str) -> Outcome {
    Outcome {
        pictures: Vec::new(),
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

/// Every wait the commands asked a site under: agent, site, wait, call.
pub(super) fn waits(commands: &[Command]) -> Vec<(AgentId, Site, Consult, Option<CallId>)> {
    (commands.iter())
        .filter_map(|command| match command {
            Command::Consult {
                agent,
                site,
                consult,
                call,
                ..
            } => Some((*agent, *site, *consult, call.as_ref().map(|call| call.id))),
            _ => None,
        })
        .collect()
}

/// The main agent, past its prompt, with a model request in flight.
pub(super) fn started() -> Engine {
    let (mut engine, _) = Engine::new();
    let opening = must(prompted(&mut engine), "the prompt was not judged");
    engine.step(pass(AgentId::MAIN, Site::PromptSubmit, opening, None));
    engine
}

pub(super) fn released(commands: &[Command]) -> Option<&Vec<Released>> {
    commands.iter().find_map(|command| match command {
        Command::Request { released, .. } => Some(released),
        _ => None,
    })
}

#[test]
fn calls_are_released_in_the_order_written_whatever_order_they_return() {
    let mut engine = started();
    let main = AgentId::MAIN;
    let asked = engine.step(Event::ModelCalls {
        agent: main,
        calls: vec![
            want("read", Kind::Read, "a.rs"),
            want("read", Kind::Read, "b.rs"),
        ],
    });
    let judged = waits(&asked);
    assert_eq!(judged.len(), 2, "both calls are judged at once: {asked:?}");
    let mut ran = Vec::new();
    for (_, site, consult, call) in &judged {
        let out = engine.step(pass(main, *site, *consult, *call));
        ran.extend(out.iter().filter_map(|command| match command {
            Command::Dispatch { permit } => Some(permit.call().id),
            _ => None,
        }));
    }
    assert_eq!(ran, [CallId(1), CallId(2)]);
    // The second returns first; its record passes; nothing is released yet.
    let back = engine.step(Event::ToolReturned {
        call: CallId(2),
        outcome: ok("b"),
    });
    let (_, site, wait, call) = waits(&back)[0];
    let out = engine.step(pass(main, site, wait, call));
    assert!(released(&out).is_none(), "released too early: {out:?}");
    let back = engine.step(Event::ToolReturned {
        call: CallId(1),
        outcome: ok("a"),
    });
    let (_, site, wait, call) = waits(&back)[0];
    let out = engine.step(pass(main, site, wait, call));
    let rows = released(&out).map(|rows| {
        rows.iter()
            .filter_map(|row| match row {
                Released::Result { call, .. } => Some(*call),
                _ => None,
            })
            .collect::<Vec<_>>()
    });
    assert_eq!(rows, Some(vec![CallId(1), CallId(2)]));
}

#[test]
fn a_step_of_more_calls_than_the_limit_is_refused_whole() {
    let mut engine = started();
    let calls = (0..33)
        .map(|n| want("read", Kind::Read, &format!("{n}.rs")))
        .collect();
    let out = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls,
    });
    assert!(waits(&out).is_empty(), "no call was judged: {out:?}");
    let rows = released(&out).map(Vec::as_slice).unwrap_or_default();
    assert_eq!(rows.len(), 33, "{out:?}");
    assert!(
        rows.iter()
            .all(|row| matches!(row, Released::Refusal { reason, .. }
                if reason.contains("33 calls") && reason.contains("none was run"))),
        "{out:?}"
    );
    // Each rejected item has a call id and a refused released line.
    let lines: Vec<_> = (out.iter())
        .filter_map(|command| match command {
            Command::Release(release) => Some((release.call, release.how)),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 33, "{out:?}");
    assert!(
        lines
            .iter()
            .all(|(_, how)| *how == crate::engine::report::How::Refused)
    );
    let mut ids: Vec<_> = lines.iter().map(|(id, _)| *id).collect();
    ids.dedup();
    assert_eq!(ids.len(), 33);
}

/// One call of `agent`, passed at both sites and recorded: the next
/// commands, with its request.
fn round(engine: &mut Engine, agent: AgentId) -> Vec<Command> {
    let asked = engine.step(Event::ModelCall {
        agent,
        tool: "read".into(),
        kind: Kind::Read,
        subject: "x.rs".into(),
        args: String::new(),
    });
    let (_, site, wait, call) = waits(&asked)[0];
    let id = call.unwrap_or(CallId(0));
    engine.step(pass(agent, site, wait, call));
    let back = engine.step(Event::ToolReturned {
        call: id,
        outcome: ok("x"),
    });
    let (_, site, wait, call) = waits(&back)[0];
    engine.step(pass(agent, site, wait, call))
}

#[test]
fn a_child_asks_the_model_only_while_it_has_requests_left() {
    let mut engine = started();
    let main = AgentId::MAIN;
    let child = spawned(&mut engine, main, CallId(1));
    // The prompt's request was the first of its DEFAULT_FUEL.
    let mut requests = 1;
    loop {
        let out = round(&mut engine, child);
        if released(&out).is_none() {
            assert!(
                out.iter().any(
                    |c| matches!(c, Command::Show(View::TurnEnded { agent, .. }) if *agent == child)
                ),
                "{out:?}"
            );
            break;
        }
        requests += 1;
        assert!(requests <= DEFAULT_FUEL, "a request went out with no fuel");
    }
    assert_eq!(requests, DEFAULT_FUEL);
    // The parent heard why, and its account holds everything again.
    assert_eq!(engine.phase(child), Some(Phase::Idle));
    let state = &engine.agents[&main];
    assert_eq!(state.budget.live, 0);
    assert_eq!(state.budget.reserved, 0);
    assert_eq!(state.budget.fuel, ROOT_FUEL - 1 - DEFAULT_FUEL);
}

#[test]
fn a_child_gives_back_what_it_did_not_spend() {
    let mut engine = started();
    let main = AgentId::MAIN;
    let child = spawned(&mut engine, main, CallId(1));
    assert_eq!(engine.agents[&main].budget.live, 1);
    assert_eq!(
        engine.agents[&main].budget.fuel,
        ROOT_FUEL - 1 - DEFAULT_FUEL
    );
    engine.step(Event::Interrupt { agent: child });
    let state = &engine.agents[&main];
    // The child spent its first request; the other 19 came back, once.
    assert_eq!(state.budget.fuel, ROOT_FUEL - 1 - 1);
    assert_eq!((state.budget.live, state.budget.reserved), (0, 0));
    assert!(!engine.agents[&child].budget.open);
    // Ending it again gives nothing back.
    engine.step(Event::Interrupt { agent: child });
    assert_eq!(engine.agents[&main].budget.fuel, ROOT_FUEL - 2);
}

#[test]
fn a_spawn_past_the_depth_is_a_call_that_failed() {
    let mut engine = started();
    let main = AgentId::MAIN;
    let child = spawned(&mut engine, main, CallId(1));
    let grandchild = spawned(&mut engine, child, CallId(2));
    let asked = engine.step(Event::ModelCall {
        agent: grandchild,
        tool: "spawn".into(),
        kind: Kind::Spawn,
        subject: "deeper".into(),
        args: "task".into(),
    });
    let (_, site, wait, call) = waits(&asked)[0];
    let out = engine.step(pass(grandchild, site, wait, call));
    assert!(
        !out.iter()
            .any(|c| matches!(c, Command::Show(View::AgentAdded { .. }))),
        "{out:?}"
    );
    let outcome = out.iter().find_map(|command| match command {
        Command::Consult {
            site: Site::SubagentReturn,
            outcome: Some(outcome),
            ..
        } => Some(outcome),
        _ => None,
    });
    assert!(
        outcome.is_some_and(|o| o.status == Status::Error && o.text.contains("no deeper")),
        "{out:?}"
    );
}

#[test]
fn a_parent_may_have_only_so_many_children_live() {
    let mut engine = started();
    let main = AgentId::MAIN;
    // Eight children live already (the engine's own count of them).
    if let Some(state) = engine.agents.get_mut(&main) {
        state.budget.live = DEFAULT_LIVE;
    }
    let asked = engine.step(Event::ModelCalls {
        agent: main,
        calls: vec![want("spawn", Kind::Spawn, "ninth")],
    });
    let (_, site, wait, call) = waits(&asked)[0];
    let out = engine.step(pass(main, site, wait, call));
    assert!(
        !out.iter()
            .any(|c| matches!(c, Command::Show(View::AgentAdded { .. })))
    );
    let refused = out.iter().any(|command| {
        matches!(
            command,
            Command::Consult { outcome: Some(o), .. }
                if o.text == "not started: eight children work; wait for one"
        )
    });
    assert!(refused, "{out:?}");
}

/// The tape of two children asked for in one step, finishing in the
/// order given; what the parent's next request carries.
fn two_children(order: [usize; 2], interleave: bool) -> Vec<Released> {
    let mut engine = started();
    let main = AgentId::MAIN;
    let asked = engine.step(Event::ModelCalls {
        agent: main,
        calls: vec![
            want("spawn", Kind::Spawn, "first"),
            want("spawn", Kind::Spawn, "second"),
        ],
    });
    let mut kids = Vec::new();
    for (_, site, wait, call) in waits(&asked) {
        let started = engine.step(pass(main, site, wait, call));
        for (kid, site, wait, call) in waits(&started) {
            engine.step(pass(kid, site, wait, call));
            kids.push(kid);
        }
    }
    assert_eq!(kids.len(), 2);
    let say = |engine: &mut Engine, n: usize| {
        engine.step(Event::ModelText {
            agent: kids[n],
            text: format!("report {n}"),
        });
    };
    if interleave {
        say(&mut engine, order[0]);
        say(&mut engine, order[1]);
    }
    let mut last = Vec::new();
    for n in order {
        if !interleave {
            say(&mut engine, n);
        }
        let done = engine.step(Event::ModelDone { agent: kids[n] });
        let (kid, site, wait, call) = waits(&done)[0];
        let ended = engine.step(pass(kid, site, wait, call));
        // The child's end reaches its parent's spawn call at its return site.
        for (agent, site, wait, call) in waits(&ended) {
            last = engine.step(pass(agent, site, wait, call));
        }
    }
    released(&last).cloned().unwrap_or_default()
}

#[test]
fn the_same_children_in_either_order_give_the_parent_the_same_request() {
    let forward = two_children([0, 1], false);
    assert!(!forward.is_empty(), "the parent was not asked again");
    for (order, interleave) in [([1, 0], false), ([0, 1], true), ([1, 0], true)] {
        let again = two_children(order, interleave);
        // Each child's report is its own, so the rows are compared whole:
        // the calls are released at positions 0 and 1, not as they ended.
        let calls = |rows: &[Released]| -> Vec<CallId> {
            rows.iter()
                .filter_map(|row| match row {
                    Released::Result { call, .. } => Some(*call),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(calls(&again), calls(&forward), "{order:?} {interleave}");
        assert_eq!(calls(&forward), [CallId(1), CallId(2)]);
        let texts = |rows: &[Released]| -> Vec<String> {
            rows.iter()
                .filter_map(|row| match row {
                    Released::Result { outcome, .. } => Some(outcome.text.clone()),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(texts(&again), texts(&forward), "{order:?} {interleave}");
    }
}
