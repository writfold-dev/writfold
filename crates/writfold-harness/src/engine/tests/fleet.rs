//! One writer to a tree (#526), seen through the engine: write is a grant
//! lent to one child at a time, a second child that asks for the shared
//! tree is refused with the step that meets it, and the write comes back to
//! its parent when the child ends. The kernels decide; the engine carries
//! it out.
use super::batch::{started, waits, want};
use super::children::pass;
use crate::engine::{Engine, Tree};
use crate::event::{Command, Event, Released, View, Wanted};
use crate::id::AgentId;
use crate::tool::Kind;

pub(super) fn spawn_wanted(name: &str, args: &str) -> Wanted {
    spawn(name, args)
}

fn spawn(name: &str, args: &str) -> Wanted {
    Wanted {
        args: args.into(),
        ..want("spawn", Kind::Spawn, name)
    }
}

/// `main` asks for these calls in one step and every site passes; what the
/// engine did after, and the children added.
fn step_of(engine: &mut Engine, calls: Vec<Wanted>) -> (Vec<Command>, Vec<AgentId>) {
    let first = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls,
    });
    settle(engine, first)
}

/// Pass every site the commands wait on, and the ones that follow.
pub(super) fn settle(engine: &mut Engine, mut all: Vec<Command>) -> (Vec<Command>, Vec<AgentId>) {
    let mut kids = Vec::new();
    let mut queue = waits(&all);
    while !queue.is_empty() {
        let (agent, site, wait, call) = queue.remove(0);
        let next = engine.step(pass(agent, site, wait, call));
        for command in &next {
            if let Command::Show(View::AgentAdded { agent, .. }) = command {
                kids.push(*agent);
            }
        }
        queue.extend(waits(&next));
        all.extend(next);
    }
    (all, kids)
}

fn said(commands: &[Command], what: &str) -> bool {
    commands.iter().any(|command| match command {
        Command::Request { released, .. } => released.iter().any(|item| match item {
            Released::Result { outcome, .. } => outcome.text.contains(what),
            _ => false,
        }),
        _ => false,
    })
}

#[test]
fn the_main_agent_writes_in_the_shared_tree_to_begin_with() {
    let engine = started();
    assert!(engine.may_write(AgentId::MAIN));
    assert_eq!(engine.tree_of(AgentId::MAIN), Some(Tree::Shared));
}

#[test]
fn a_child_that_asks_to_write_is_lent_the_shared_tree_and_its_parent_stops_writing() {
    let mut engine = started();
    let (_, kids) = step_of(
        &mut engine,
        vec![spawn("w", r#"{"task":"go","write":true}"#)],
    );
    assert_eq!(kids.len(), 1);
    assert!(engine.may_write(kids[0]));
    assert!(!engine.may_write(AgentId::MAIN));
    assert_eq!(engine.tree_of(kids[0]), Some(Tree::Shared));
}

#[test]
fn a_child_that_does_not_ask_to_write_never_holds_it() {
    let mut engine = started();
    let (_, kids) = step_of(&mut engine, vec![spawn("r", "just read")]);
    assert_eq!(kids.len(), 1);
    assert!(!engine.may_write(kids[0]));
    assert!(engine.may_write(AgentId::MAIN));
}

#[test]
fn a_second_child_asking_for_the_shared_tree_is_refused_with_the_step_that_meets_it() {
    let mut engine = started();
    let (commands, kids) = step_of(
        &mut engine,
        vec![
            spawn("one", r#"{"task":"a","write":true}"#),
            spawn("two", r#"{"task":"b","write":true}"#),
        ],
    );
    assert_eq!(kids.len(), 1, "{commands:?}");
    assert!(engine.may_write(kids[0]));
    // The writer ends: the write is the parent's again, and the parent's
    // next request carries the second spawn's refusal and the step to take.
    let first = engine.step(Event::Interrupt { agent: kids[0] });
    let (ended, _) = settle(&mut engine, first);
    assert!(engine.may_write(AgentId::MAIN));
    assert!(said(&ended, "the shared tree has a writer"), "{ended:?}");
    assert!(said(&ended, r#"{"tree": "own"}"#), "{ended:?}");
}

#[test]
fn a_tree_of_its_own_is_refused_until_the_host_can_make_one() {
    let mut engine = started();
    let (_, kids) = step_of(
        &mut engine,
        vec![spawn("o", r#"{"task":"a","tree":"own"}"#)],
    );
    assert!(kids.is_empty());
    assert!(engine.may_write(AgentId::MAIN));
}

#[test]
fn a_child_in_a_tree_of_its_own_writes_there_while_the_shared_writer_goes_on() {
    let (mut engine, _) = Engine::new();
    engine = engine.with_own_trees();
    let opening = super::must(super::prompted(&mut engine), "the prompt was not judged");
    engine.step(pass(
        AgentId::MAIN,
        crate::site::Site::PromptSubmit,
        opening,
        None,
    ));
    let (_, kids) = step_of(
        &mut engine,
        vec![
            spawn("shared", r#"{"task":"a","write":true}"#),
            spawn("own", r#"{"task":"b","tree":"own"}"#),
        ],
    );
    assert_eq!(kids.len(), 2);
    assert_eq!(engine.tree_of(kids[1]), Some(Tree::Own(1)));
    assert!(engine.may_write(kids[0]) && engine.may_write(kids[1]));
    assert!(!engine.may_write(AgentId::MAIN));
}

#[test]
fn a_lender_that_edits_while_its_child_holds_the_tree_is_refused() {
    let mut engine = started();
    let (commands, _) = step_of(
        &mut engine,
        vec![
            spawn("w", r#"{"task":"go","write":true}"#),
            want("edit", Kind::Write, "a.rs"),
        ],
    );
    let refused = commands.iter().any(|command| {
        matches!(command, Command::Show(View::Refused { reason, .. })
            if reason.contains("Write is not granted"))
    });
    assert!(refused, "{commands:?}");
}

/// The write grant each dispatched `run` of `commands` was given, with its
/// agent.
fn run_writes(commands: &[Command]) -> Vec<(AgentId, bool)> {
    (commands.iter())
        .filter_map(|command| match command {
            Command::Dispatch { permit } if permit.call().tool == "run" => {
                Some((permit.call().agent, permit.allowed().agent.write))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_command_runs_with_no_write_while_a_child_holds_the_shared_tree() {
    let mut engine = started();
    let (commands, kids) = step_of(
        &mut engine,
        vec![
            spawn("w", r#"{"task":"go","write":true}"#),
            want("run", Kind::Shell, "echo"),
        ],
    );
    assert!(!engine.may_write(AgentId::MAIN));
    assert_eq!(run_writes(&commands), vec![(AgentId::MAIN, false)]);
    // The writer's own command has it.
    let first = engine.step(Event::ModelCalls {
        agent: kids[0],
        calls: vec![want("run", Kind::Shell, "echo")],
    });
    let (commands, _) = settle(&mut engine, first);
    assert_eq!(run_writes(&commands), vec![(kids[0], true)], "{commands:?}");
}

#[test]
fn a_kb_call_is_judged_by_what_its_tool_said_it_needs() {
    use crate::wants::{Act, Wants};
    use writfold_core::native::grants::Effect;
    let call = crate::tool::Call {
        id: crate::id::CallId(1),
        agent: AgentId::MAIN,
        tool: "kb".into(),
        kind: Kind::Kb,
        // The line is the tool's to read, never the engine's.
        subject: "find x".into(),
        args: String::new(),
        net: false,
        shows: Vec::new(),
        commit: None,
    };
    for (said, effect) in [
        (Some(Act::Kb), Effect::Kb),
        (Some(Act::Gate), Effect::Gate),
        (Some(Act::Plan), Effect::Plan),
        // Nothing said is not a read.
        (None, Effect::Plan),
    ] {
        let wants = said.map(Wants::one);
        let judged = crate::engine::effect::of(&call, wants.as_ref());
        assert_eq!(judged, effect, "{said:?}");
    }
}
