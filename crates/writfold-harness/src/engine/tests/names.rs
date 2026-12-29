//! One address, one agent: a child's name is a plain word, and over any run
//! of spawns no two agents of a session hold one address.
use super::batch::{started, waits, want};
use super::children::pass;
use crate::engine::Engine;
use crate::engine::spawn_args::plain;
use crate::event::{Command, Event, Released};
use crate::id::{AgentId, CallId};
use crate::profile::Profile;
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
        "x-2 (asked for as \"x#2\") is at address main/x-2;",
        "x is at address main/x;",
        "x is at address main/x#2",
        "a-b (asked for as \"a/b\") is at address main/a-b;",
        "agent (asked for as \"main\") is at address main/agent;",
        "agent (asked for as \"..\") is at address main/agent#2",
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
        let name = HOSTILE[(seed >> 16) % HOSTILE.len()];
        let budget = engine.agents[&parent].budget;
        let (child, _): (_, Vec<Command>) =
            engine.add_agent(name, Some((parent, CallId(n))), budget, Vec::new());
        agents.push(child);
    }
    let held: BTreeSet<&str> = (engine.agents.values())
        .map(|state| state.address.as_str())
        .collect();
    assert_eq!(held.len(), engine.agents.len());
}

/// A profile's ID is its own name, whatever its length, and the subject
/// that looks the profile up stays as asked.
#[test]
fn a_name_that_was_plain_is_kept() {
    let long = "a-reviewer-of-everything-that-was-ever-written";
    for id in [long, "a--b", "7", "Tester", "under_score"] {
        assert_eq!(plain(id), id);
    }
    assert_eq!(plain("main"), "agent");
    assert_eq!(plain("tester.v2"), "tester-v2");
}

/// An alias created by the former rule must not take mail for a future
/// canonical address. Only the host can assign the `#2` suffix.
#[test]
fn an_unassigned_suffix_cannot_route_to_a_hostile_name() {
    let mut engine = started();
    spawning(&mut engine, &["x#2"]);
    assert!(engine.at_address("main/x#2").is_empty());
    assert!(
        engine
            .queue(crate::bus::Sender::Operator, "main/x#2", "hello".into())
            .is_err()
    );
    assert_eq!(engine.at_address("main/x-2").len(), 1);
}

/// Mail and `adopt` in a journal of 0.6.0-dev.91.7 name agents as that
/// release addressed them.
#[test]
fn a_former_address_still_finds_its_agent() {
    let mut engine = started();
    engine.former_addresses = true;
    spawning(&mut engine, &["a/b", "main"]);
    for (former, now) in [("main/a/b", "main/a-b"), ("main/main", "main/agent")] {
        let found = engine.at_address(former);
        assert_eq!(found.len(), 1, "{former}");
        assert_eq!(found[0].1.address, now);
    }
}

#[test]
fn an_old_and_a_new_sitting_can_use_the_same_spelling_for_different_children() {
    let mut engine = started();
    let mut setup = crate::event::Setup {
        standings: Default::default(),
        own_trees: false,
        former_addresses: true,
        requests: None,
        compact: None,
        no_operator: false,
    };
    engine.step(Event::Configure(Box::new(setup.clone())));
    spawning(&mut engine, &["a/b", "a-b"]);
    let old = engine.at_address("main/a-b");
    assert_eq!(old.len(), 1);
    assert_eq!(old[0].1.address, "main/a-b#2");
    setup.former_addresses = false;
    engine.step(Event::Configure(Box::new(setup)));
    let new = engine.at_address("main/a-b");
    assert_eq!(new.len(), 1);
    assert_eq!(new[0].1.former, "main/a/b");
    assert!(engine.at_address("main/a/b").is_empty());
}

/// A profile is found by the name as asked, exactly, whatever that name
/// looks like, and the call the sites judge keeps it.
#[test]
fn a_profile_is_found_by_the_name_as_asked() {
    let long = "a-reviewer-of-everything-that-was-ever-written";
    for (id, asked, found) in [
        (long, long, true),
        ("a--b", "a--b", true),
        ("main", "main", true),
        ("tester", "Tester", false),
        ("a-b", "a/b", false),
    ] {
        let mut engine = started();
        engine.step(Event::Profiles(vec![Profile {
            id: id.into(),
            asks: Vec::new(),
            fuel: Some(3),
            own: false,
            model: None,
            effort: None,
            askable: None,
            rows: Vec::new().into(),
        }]));
        let out = engine.step(Event::ModelCalls {
            agent: AgentId::MAIN,
            calls: vec![want("spawn", Kind::Spawn, asked)],
        });
        // What a site and its rules read.
        let judged: Vec<&str> = (out.iter())
            .filter_map(|command| match command {
                Command::Consult {
                    call: Some(call), ..
                } => Some(call.subject.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(judged, [asked]);
        for (agent, site, consult, call) in waits(&out) {
            engine.step(pass(agent, site, consult, call));
        }
        let child = engine.agents.values().find(|state| state.parent.is_some());
        let fuel = child.map(|state| state.budget.granted);
        assert_eq!(fuel == Some(3), found, "{asked} and the profile {id}");
    }
}
