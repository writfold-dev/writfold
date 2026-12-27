//! One address, one agent: a child's name is a plain word, and over any run
//! of spawns no two agents of a session hold one address.
use super::batch::{started, waits, want};
use super::children::pass;
use crate::engine::{Engine, NO_GRANTS};
use crate::event::{Command, Event, Released};
use crate::id::{AgentId, CallId};
use crate::tool::Kind;
use std::collections::BTreeSet;

const HOSTILE: [&str; 9] = ["x#2", "x", "x", "a/b", "main", "..", "", "X", "agent"];

/// The names asked for, as one step: the request that follows its spawns.
fn spawning(engine: &mut Engine, names: &[&str]) -> Vec<String> {
    let calls = (names.iter())
        .map(|name| want("spawn", Kind::Spawn, name))
        .collect();
    let mut out = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls,
    });
    for (agent, site, consult, call) in waits(&out) {
        out.extend(engine.step(pass(agent, site, consult, call)));
    }
    (engine.agents[&AgentId::MAIN].released.iter())
        .filter_map(|row| match row {
            Released::Note { source, text } if source == "spawn" => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_child_is_told_the_plain_name_it_got() {
    let mut engine = started();
    let told = spawning(&mut engine, &["x#2", "x", "x", "a/b", "main", ".."]);
    let expected = [
        "x-2 is at address main/x-2",
        "x is at address main/x;",
        "x is at address main/x#2",
        "a-b is at address main/a-b",
        "agent is at address main/agent;",
        "agent is at address main/agent#2",
    ];
    assert_eq!(told.len(), expected.len(), "{told:?}");
    for (told, expected) in told.iter().zip(expected) {
        assert!(told.starts_with(expected), "{told} / {expected}");
    }
}

#[test]
fn no_two_agents_of_a_session_hold_one_address() {
    let mut engine = started();
    let mut agents = vec![AgentId::MAIN];
    let mut seed = 7_usize;
    for n in 0..200_u64 {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        // Under any agent so far: names repeat at every depth.
        let parent = agents[(seed >> 8) % agents.len().min(6)];
        let name = crate::engine::spawn_args::plain(HOSTILE[(seed >> 16) % HOSTILE.len()]);
        let budget = engine.agents[&parent].budget;
        let (child, _): (_, Vec<Command>) =
            engine.add_agent(&name, Some((parent, CallId(n))), budget, NO_GRANTS);
        agents.push(child);
    }
    let held: BTreeSet<&str> = (engine.agents.values())
        .map(|state| state.address.as_str())
        .collect();
    assert_eq!(held.len(), engine.agents.len());
}
