//! What an agent may do, and what a child inherits (#478): a call whose
//! effect the agent does not hold is denied whatever its site said, the
//! plan stays with the root, and what a child ends with is the parent's again.
use super::batch::{started, waits};
use super::children::{pass, spawned};
use crate::engine::{Engine, ROOT_GRANTS};
use crate::event::{Command, Event, View};
use crate::id::{AgentId, CallId};
use crate::tool::Kind;

/// `agent` asks for one call, whose pre-tool site passes it: what follows.
fn passed(
    engine: &mut Engine,
    agent: AgentId,
    tool: &str,
    kind: Kind,
    subject: &str,
) -> Vec<Command> {
    let asked = engine.step(Event::ModelCall {
        agent,
        tool: tool.into(),
        kind,
        subject: subject.into(),
        args: String::new(),
    });
    let (_, site, wait, call) = waits(&asked)[0];
    engine.step(pass(agent, site, wait, call))
}

fn dispatched(commands: &[Command]) -> bool {
    commands
        .iter()
        .any(|c| matches!(c, Command::Dispatch { .. }))
}

fn refused_for(commands: &[Command], what: &str) -> bool {
    commands.iter().any(|command| {
        matches!(command, Command::Show(View::Refused { reason, .. })
            if reason.contains(what))
    })
}

#[test]
fn the_main_agent_may_advance_the_plan() {
    let mut engine = started();
    let out = passed(&mut engine, AgentId::MAIN, "kb", Kind::Kb, "plan advance");
    assert!(dispatched(&out), "{out:?}");
}

#[test]
fn its_child_may_not_but_may_read() {
    let mut engine = started();
    let main = AgentId::MAIN;
    let child = spawned(&mut engine, main, CallId(1));
    let out = passed(&mut engine, child, "kb", Kind::Kb, "plan advance");
    assert!(!dispatched(&out), "{out:?}");
    assert!(refused_for(&out, "Plan is not granted"), "{out:?}");
    // Its other kb effects are its own to hold: a read verb runs.
    assert!(dispatched(&passed(
        &mut engine,
        child,
        "kb",
        Kind::Kb,
        "status"
    )));
}

#[test]
fn a_child_may_not_checkpoint_either() {
    let mut engine = started();
    let main = AgentId::MAIN;
    let child = spawned(&mut engine, main, CallId(1));
    let out = passed(&mut engine, child, "kb", Kind::Kb, "checkpoint now");
    assert!(refused_for(&out, "Plan is not granted"), "{out:?}");
}

#[test]
fn an_agent_not_granted_to_spawn_has_no_children() {
    let mut engine = started();
    let main = AgentId::MAIN;
    let child = spawned(&mut engine, main, CallId(1));
    if let Some(state) = engine.agents.get_mut(&child) {
        state.grants.spawn = false;
    }
    let out = passed(&mut engine, child, "spawn", Kind::Spawn, "deeper");
    assert!(!dispatched(&out));
    assert!(refused_for(&out, "Spawn is not granted"), "{out:?}");
}

#[test]
fn a_child_holds_no_more_than_its_parent_and_the_parent_is_whole_again_at_its_end() {
    let mut engine = started();
    let main = AgentId::MAIN;
    if let Some(state) = engine.agents.get_mut(&main) {
        state.grants.write = false;
    }
    let child = spawned(&mut engine, main, CallId(1));
    assert!(!engine.agents[&child].grants.write);
    assert!(engine.agents[&child].grants.read);
    let out = passed(&mut engine, child, "edit", Kind::Write, "a.rs");
    assert!(refused_for(&out, "Write is not granted"), "{out:?}");
    engine.step(Event::Interrupt { agent: child });
    let mut want = ROOT_GRANTS;
    want.write = false;
    assert_eq!(engine.agents[&main].grants, want);
}
