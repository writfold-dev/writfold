//! What a child may ask the operator for (#552): its spawn names the
//! effects, the kernel narrows them by what its parent may ask
//! (`askable_narrow`), a request for anything else is refused with no box
//! (`request_within_askable`), and every request that is raised is labelled
//! with its agent and shares the session's one queue.
use super::batch::{started, waits, want};
use super::fleet::{settle, spawn_wanted};
use crate::engine::Engine;
use crate::event::{Command, Event, Released, View, Wanted};
use crate::id::AgentId;
use crate::question::Question;
use crate::site::Verdict;
use crate::tool::Kind;
use writfold_core::guard::Decision;
use writfold_core::native::authority::Act;

mod children;

fn spawn(engine: &mut Engine, parent: AgentId, args: &str) -> (Vec<Command>, AgentId) {
    let first = engine.step(Event::ModelCalls {
        agent: parent,
        calls: vec![spawn_wanted("reviewer", args)],
    });
    let (all, kids) = settle(engine, first);
    (all, kids.first().copied().unwrap_or(parent))
}

fn question() -> Wanted {
    let q = Question {
        text: "Which one?".into(),
        options: vec![("a".into(), "first".into()), ("b".into(), "second".into())],
        many: false,
        typed: false,
        grant: false,
        claim: false,
    };
    Wanted {
        wants: None,
        unread: false,
        net: false,
        shows: Vec::new(),
        commit: None,
        tool: "ask".into(),
        kind: Kind::Ask,
        subject: q.text.clone(),
        args: q.encode(),
    }
}

fn call(engine: &mut Engine, agent: AgentId, wanted: Wanted) -> Vec<Command> {
    let first = engine.step(Event::ModelCalls {
        agent,
        calls: vec![wanted],
    });
    settle(engine, first).0
}

fn raised(commands: &[Command]) -> Vec<AgentId> {
    (commands.iter())
        .filter_map(|command| match command {
            Command::Show(View::Asked { agent, .. }) => Some(*agent),
            _ => None,
        })
        .collect()
}

fn texts(commands: &[Command]) -> Vec<String> {
    let mut all = Vec::new();
    for command in commands {
        if let Command::Request { released, .. } = command {
            for item in released {
                if let Released::Result { outcome, .. } = item {
                    all.push(outcome.text.clone());
                }
            }
        }
    }
    all
}

fn notes(engine: &Engine) -> Vec<String> {
    (engine.agents[&AgentId::MAIN].released.iter())
        .filter_map(|item| match item {
            Released::Note { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_child_asks_for_nothing_unless_its_spawn_names_it() {
    let mut engine = started();
    let (_, kid) = spawn(&mut engine, AgentId::MAIN, "go");
    let askable = &engine.agents[&kid].askable;
    assert!(
        !askable.contains(&Act::Ask)
            && !askable.contains(&Act::Run)
            && !askable.contains(&Act::Write)
            && !askable.contains(&Act::Reach)
    );
}

#[test]
fn a_child_that_may_not_ask_is_refused_with_no_request() {
    let mut engine = started();
    let (_, kid) = spawn(&mut engine, AgentId::MAIN, "go");
    let out = call(&mut engine, kid, question());
    assert!(raised(&out).is_empty(), "a request was raised: {out:?}");
    assert!(engine.waiting().is_empty());
    let said = texts(&out);
    assert!(
        said.iter().any(|t| t.contains("may not ask the operator")),
        "{said:?}"
    );
}

#[test]
fn a_child_whose_spawn_names_ask_raises_a_request_labelled_with_it() {
    let mut engine = started();
    let (_, kid) = spawn(
        &mut engine,
        AgentId::MAIN,
        r#"{"task":"go","askable":["ask"]}"#,
    );
    let out = call(&mut engine, kid, question());
    assert_eq!(raised(&out), [kid]);
    assert_eq!(engine.waiting().len(), 1);
}

#[test]
fn the_spawn_result_says_what_was_given_and_what_was_dropped() {
    let mut engine = started();
    let first = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![spawn_wanted(
            "w",
            r#"{"task":"go","askable":["ask","fly"]}"#,
        )],
    });
    let (_, kids) = settle(&mut engine, first);
    // An unknown effect name is dropped whole: the child may ask for nothing.
    assert_eq!(kids.len(), 1);
    assert!(!engine.agents[&kids[0]].askable.contains(&Act::Run));
    let said = notes(&engine);
    assert!(
        said.iter()
            .any(|t| t.contains("it may ask the operator for: nothing")),
        "{said:?}"
    );
    let mut engine = started();
    let (_, kid) = spawn(
        &mut engine,
        AgentId::MAIN,
        r#"{"task":"go","askable":["ask","shell"]}"#,
    );
    let said = notes(&engine);
    assert!(
        said.iter()
            .any(|t| t.contains("it may ask the operator for: shell, ask")),
        "{said:?}"
    );
    assert!(engine.agents[&kid].askable.contains(&Act::Run));
}

#[test]
fn a_grandchild_may_not_ask_for_more_than_its_parent_may() {
    let mut engine = started();
    let (_, kid) = spawn(
        &mut engine,
        AgentId::MAIN,
        r#"{"task":"go","askable":["ask"]}"#,
    );
    let (_, grand) = spawn(
        &mut engine,
        kid,
        r#"{"task":"go","askable":["ask","shell","network"]}"#,
    );
    let held = &engine.agents[&grand].askable;
    assert!(held.contains(&Act::Ask) || grand == kid);
    assert!(!held.contains(&Act::Run) && !held.contains(&Act::Reach));
}

/// `agent` wants a shell call outside the sandbox and the site answers
/// `ask`: what the engine then commanded.
fn asked_shell(engine: &mut Engine, agent: AgentId) -> Vec<Command> {
    asked_with(engine, agent, "{}")
}

/// A command of `agent` with `args`, at a site that asks about it.
fn asked_with(engine: &mut Engine, agent: AgentId, args: &str) -> Vec<Command> {
    let mut wanted = want("shell", Kind::Shell, "make deploy");
    wanted.args = args.into();
    let first = engine.step(Event::ModelCalls {
        agent,
        calls: vec![wanted],
    });
    let mut all = Vec::new();
    for (who, site, consult, call) in waits(&first) {
        all.extend(engine.step(Event::Verdict {
            agent: who,
            site,
            consult,
            call,
            verdict: Verdict {
                decision: Decision::Ask.into(),
                ..Verdict::pass()
            },
        }));
    }
    all
}

#[test]
fn a_shell_request_outside_the_askable_set_is_refused_and_raises_nothing() {
    let mut engine = started();
    let (_, kid) = spawn(
        &mut engine,
        AgentId::MAIN,
        r#"{"task":"go","askable":["ask"]}"#,
    );
    let out = asked_shell(&mut engine, kid);
    assert!(raised(&out).is_empty(), "a request was raised: {out:?}");
    assert!(engine.waiting().is_empty());
}

#[test]
fn a_shell_request_inside_the_askable_set_is_raised_with_its_agent() {
    let mut engine = started();
    let (_, kid) = spawn(
        &mut engine,
        AgentId::MAIN,
        r#"{"task":"go","askable":["shell"]}"#,
    );
    let out = asked_shell(&mut engine, kid);
    assert_eq!(raised(&out), [kid]);
}

/// #1371: no answer takes a child that lacks a right out of the sandbox.
#[test]
fn a_child_that_lacks_a_right_is_not_asked_out_of_the_sandbox() {
    let mut engine = started();
    let args = r#"{"task":"go","askable":["shell"]}"#;
    let (_, kid) = spawn(&mut engine, AgentId::MAIN, args);
    let out = asked_with(&mut engine, kid, r#"{"outside":true,"why":"test"}"#);
    assert!(raised(&out).is_empty(), "a request was raised: {out:?}");
}

#[test]
fn two_children_asking_in_one_step_are_queued_in_the_order_the_engine_took_them() {
    let mut engine = started();
    let args = r#"{"task":"go","askable":["ask"]}"#;
    let first = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![spawn_wanted("one", args), spawn_wanted("two", args)],
    });
    let (_, kids) = settle(&mut engine, first);
    assert_eq!(kids.len(), 2);
    call(&mut engine, kids[1], question());
    call(&mut engine, kids[0], question());
    let queue: Vec<AgentId> = engine.asks.iter().map(|open| open.agent).collect();
    assert_eq!(queue, [kids[1], kids[0]]);
}

#[test]
fn a_session_approval_never_enters_a_childs_grants() {
    let mut engine = started();
    let (_, kid) = spawn(&mut engine, AgentId::MAIN, "go");
    let before = engine.agents[&kid].lacks.clone();
    asked_shell(&mut engine, AgentId::MAIN);
    assert_eq!(engine.agents[&kid].lacks, before);
    assert!(!engine.agents[&kid].askable.contains(&Act::Run));
}

#[test]
fn interrupting_the_parent_withdraws_a_childs_open_request() {
    let mut engine = started();
    let (_, kid) = spawn(
        &mut engine,
        AgentId::MAIN,
        r#"{"task":"go","askable":["ask"]}"#,
    );
    call(&mut engine, kid, question());
    assert_eq!(engine.waiting().len(), 1);
    engine.step(Event::Interrupt {
        agent: AgentId::MAIN,
    });
    assert!(engine.waiting().is_empty());
    assert!(engine.asks.is_empty());
}
