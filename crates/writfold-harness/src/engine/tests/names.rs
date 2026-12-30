//! One address, one agent (#1838): spawn names must be valid lowercase ASCII
//! slugs (1..=32, letter first, `[a-z0-9-]`, never `main`), odd names are
//! refused with the slug rule, and over any run of spawns (including ended
//! agents) no two agents of a session ever hold one address.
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
fn odd_names_are_refused_with_the_slug_rule_and_valid_slugs_get_unique_addresses() {
    let mut engine = started();
    let calls = [
        "x#2",
        "x",
        "x",
        "a/b",
        "main",
        "..",
        "",
        "Upper",
        "0bad",
        "a-valid-slug-name-exceeding-32-ch",
    ]
    .into_iter()
    .map(|name| want("spawn", Kind::Spawn, name))
    .collect();
    // Batch max is 8, so split into two steps.
    let (first_half, second_half) = {
        let mut all: Vec<_> = calls;
        let rest = all.split_off(6);
        (all, rest)
    };
    let out1 = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: first_half,
    });
    let mut returned1 = Vec::new();
    for (agent, site, consult, call) in waits(&out1) {
        returned1.extend(engine.step(pass(agent, site, consult, call)));
    }
    let notes: Vec<String> = (engine.agents[&AgentId::MAIN].released.iter())
        .filter_map(|row| match row {
            Released::Note { source, text } if source == "spawn" => Some(text.clone()),
            _ => None,
        })
        .collect();
    // Only the two valid `"x"` spawns started; `"x#2"`, `"a/b"`, `"main"`, `".."` were refused!
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[0].starts_with("x is at address main/x;"), "{notes:?}");
    assert!(
        notes[1].starts_with("x is at address main/x#2;"),
        "{notes:?}"
    );

    // Refused spawns returned an error mentioning the slug rule.
    let errors: Vec<String> = (engine.agents[&AgentId::MAIN].calls.iter())
        .filter_map(|held| held.outcome.as_ref())
        .map(|o| o.text.clone())
        .collect();
    assert_eq!(errors.len(), 4, "{errors:?}");
    for err in &errors {
        assert!(
            err.contains("not a valid agent name") && err.contains("1 to 32"),
            "{err}"
        );
    }

    // Second batch: `""`, `"Upper"`, `"0bad"`, and 33-char name are all refused.
    let mut engine2 = started();
    let out2 = engine2.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: second_half,
    });
    for (agent, site, consult, call) in waits(&out2) {
        engine2.step(pass(agent, site, consult, call));
    }
    // No child was added for any invalid slug.
    assert_eq!(engine2.agents.len(), 1);
}

#[test]
fn ended_agent_suffix_is_never_reused_in_the_same_session() {
    let mut engine = started();
    let first = spawning(&mut engine, &["worker"]);
    assert_eq!(first.len(), 1);
    assert!(first[0].starts_with("worker is at address main/worker;"));
    // Interrupt/finish the first worker so it is ended.
    let kid1 = engine
        .agents
        .keys()
        .copied()
        .find(|id| *id != AgentId::MAIN)
        .unwrap_or(AgentId::MAIN);
    engine.step(Event::Interrupt { agent: kid1 });
    assert!(crate::engine::is_finished(&engine, kid1));
    // Spawn another `worker` under `main`: must get `main/worker#2`, never `main/worker`!
    let (kid2, _) = engine.add_agent(
        "worker",
        Some((AgentId::MAIN, CallId(99))),
        engine.agents[&AgentId::MAIN].budget,
        Vec::new(),
    );
    assert_eq!(
        crate::engine::address_of(&engine, kid2),
        Some("main/worker#2")
    );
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

/// `plain` helper stays well-behaved for display labels.
#[test]
fn a_name_that_was_plain_is_kept() {
    let long = "a-reviewer-of-everything-that-was-ever-written";
    for id in [long, "a--b", "7", "Tester", "under_score"] {
        assert_eq!(plain(id), id);
    }
    assert_eq!(plain("main"), "agent");
    assert_eq!(plain("tester.v2"), "tester-v2");
}

/// An unassigned suffix cannot route to a hostile name; hostile spawn is refused.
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
    assert!(engine.at_address("main/x-2").is_empty());
}

/// Mail and `adopt` in a journal of 0.6.0-dev.91.7 name agents as that
/// release addressed them (when `former_addresses = true`).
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

/// A declared profile with a valid slug ID is found by its name; non-slug
/// spawn names are refused.
#[test]
fn a_profile_is_found_by_the_name_as_asked() {
    for (id, asked, found) in [
        ("reviewer-short", "reviewer-short", true),
        ("a--b", "a--b", true),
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
