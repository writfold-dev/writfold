//! The spawns of one response share what the parent has (#525): the engine
//! fixes the share when the response arrives, and the kernel does the rest.
//! What the kernel promises is proved in `Calculus.Budget`; these show the
//! engine asks it the right question.
use super::batch::{started, waits, want};
use super::children::pass;
use super::fleet::{settle, spawn_wanted};
use crate::engine::{Engine, ROOT_FUEL};
use crate::event::{Command, Event, Released, Wanted};
use crate::id::AgentId;
use crate::tool::Kind;
use writfold_core::native::budget::DEFAULT_FUEL;

fn spawns(names: &[&str]) -> Vec<Wanted> {
    (names.iter())
        .map(|name| want("spawn", Kind::Spawn, name))
        .collect()
}

/// `parent` asks for these in one response and every site passes.
fn step(engine: &mut Engine, parent: AgentId, calls: Vec<Wanted>) -> (Vec<Command>, Vec<AgentId>) {
    let first = engine.step(Event::ModelCalls {
        agent: parent,
        calls,
    });
    settle(engine, first)
}

fn granted(engine: &Engine, kids: &[AgentId]) -> Vec<u64> {
    kids.iter()
        .filter_map(|kid| engine.agents.get(kid))
        .map(|state| state.budget.granted)
        .collect()
}

fn told(commands: &[Command]) -> String {
    let mut all = String::new();
    for command in commands {
        if let Command::Request { released, .. } = command {
            for item in released {
                if let Released::Result { outcome, .. } = item {
                    all.push_str(&outcome.text);
                    all.push('\n');
                }
            }
        }
    }
    all
}

#[test]
fn eight_children_at_once_each_get_an_equal_share_and_the_parent_keeps_more() {
    let mut engine = started();
    let names = ["a", "b", "c", "d", "e", "f", "g", "h"];
    let (_, kids) = step(&mut engine, AgentId::MAIN, spawns(&names));
    // An equal share would be more than the most a child gets unasked.
    assert_eq!(granted(&engine, &kids), [DEFAULT_FUEL; 8]);
    let left = engine.agents[&AgentId::MAIN].budget.fuel;
    assert_eq!(left, ROOT_FUEL - 1 - 8 * DEFAULT_FUEL);
}

#[test]
fn two_coordinators_each_start_two_readers() {
    let mut engine = started();
    let (_, coordinators) = step(&mut engine, AgentId::MAIN, spawns(&["one", "two"]));
    assert_eq!(granted(&engine, &coordinators), [DEFAULT_FUEL; 2]);
    for coordinator in coordinators {
        let (_, readers) = step(&mut engine, coordinator, spawns(&["x", "y"]));
        // 19 after its own request: (19 - 1) / 3.
        assert_eq!(granted(&engine, &readers), [6, 6]);
        assert_eq!(engine.agents[&coordinator].budget.fuel, 19 - 12);
    }
}

#[test]
fn an_unread_spawn_takes_no_share_from_its_sibling() {
    let mut engine = started();
    let mut unread = want("spawn", Kind::Spawn, "");
    unread.unread = true;
    unread.wants = Some(Err("spawn: missing task".into()));
    let good = spawn_wanted("big", r#"{"task":"go","requests":298}"#);
    let (_, kids) = step(&mut engine, AgentId::MAIN, vec![unread, good]);
    assert_eq!(granted(&engine, &kids), [ROOT_FUEL - 2]);
}

#[test]
fn even_without_a_reason_an_unread_spawn_is_refused_before_a_site_is_asked() {
    let mut engine = started();
    let mut unread = want("spawn", Kind::Spawn, "child");
    unread.unread = true;
    let out = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![unread],
    });
    assert!(waits(&out).is_empty(), "{out:?}");
    assert!(matches!(
        super::batch::released(&out).map(Vec::as_slice),
        Some([Released::Refusal { .. }])
    ));
}

#[test]
fn a_number_the_model_names_may_take_the_parents_part_of_the_share() {
    let mut engine = started();
    // More than that is not quietly given less (#1581).
    let more = spawn_wanted("bigger", r#"{"task":"go","requests":299}"#);
    let (all, kids) = step(&mut engine, AgentId::MAIN, vec![more]);
    assert!(kids.is_empty(), "{all:?}");
    assert!(told(&all).contains("299 model requests were asked and 298 can be granted"));
    let mut engine = started();
    let asked = spawn_wanted("big", r#"{"task":"go","requests":298}"#);
    let (_, kids) = step(&mut engine, AgentId::MAIN, vec![asked]);
    // All but the one request the parent keeps.
    assert_eq!(granted(&engine, &kids), [ROOT_FUEL - 2]);
    assert_eq!(engine.agents[&AgentId::MAIN].budget.fuel, 1);
}

#[test]
fn a_spawn_that_would_get_no_request_is_not_started_and_says_why() {
    let mut engine = started();
    if let Some(state) = engine.agents.get_mut(&AgentId::MAIN) {
        state.budget.fuel = 1;
    }
    let asked = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: spawns(&["late"]),
    });
    let (_, site, wait, call) = waits(&asked)[0];
    let out = engine.step(pass(AgentId::MAIN, site, wait, call));
    let (all, kids) = settle(&mut engine, out);
    assert!(kids.is_empty(), "{all:?}");
    let said = told(&all);
    assert!(said.contains("no model request is left"), "{said}");
    assert!(said.contains("next: "), "{said}");
}
