//! Spawn by profile (#531): a declared profile says what the child asks
//! for (effects, request budget, tree), and the kernel still narrows it by
//! what the parent holds; an undeclared name is a spawn with what the call
//! itself asks.
use super::batch::started;
use super::fleet::{settle, spawn_wanted};
use crate::engine::{Engine, Tree};
use crate::event::{Command, Event, View};
use crate::id::AgentId;
use crate::profile::{Profile, acts_named};
use writfold_core::native::authority::Act;

fn profile(id: &str, effects: &[&str], fuel: Option<u64>, own: bool) -> Profile {
    Profile {
        id: id.into(),
        asks: acts_named(effects.iter().copied()).unwrap_or_default(),
        fuel,
        own,
        model: None,
        effort: None,
        askable: None,
        rows: vec![(format!("agent:{id}"), format!("You are the {id}."))].into(),
    }
}

fn spawned_with(engine: &mut Engine, name: &str, args: &str) -> (Vec<Command>, Vec<AgentId>) {
    let first = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![spawn_wanted(name, args)],
    });
    settle(engine, first)
}

fn spawned(engine: &mut Engine, name: &str, args: &str) -> Vec<AgentId> {
    spawned_with(engine, name, args).1
}

#[test]
fn a_profile_asks_and_the_child_holds_only_that() {
    let mut engine = started();
    engine.step(Event::Profiles(vec![profile(
        "reviewer",
        &["read", "kb", "skill"],
        Some(7),
        false,
    )]));
    let (shown, kids) = spawned_with(&mut engine, "reviewer", "check it");
    assert_eq!(kids.len(), 1);
    let state = &engine.agents[&kids[0]];
    assert!(state.holds(Act::Read) && state.holds(Act::Kb) && state.holds(Act::Skill));
    assert!(
        !state.holds(Act::Write)
            && !state.holds(Act::Run)
            && !state.holds(Act::Spawn)
            && !state.holds(Act::Mail)
            && !state.holds(Act::Reach)
    );
    assert_eq!(engine.agents[&kids[0]].budget.granted, 7);
    let said = shown.iter().any(|c| {
        matches!(c,
        Command::Show(View::Injected { agent, source, text })
            if *agent == kids[0] && source == "agent:reviewer" && text == "You are the reviewer.")
    });
    assert!(
        said,
        "the profile's rows were not put in the child's context: {shown:?}"
    );
}

#[test]
fn a_profile_cannot_grant_what_its_parent_does_not_hold() {
    let mut engine = started();
    if let Some(state) = engine.agents.get_mut(&AgentId::MAIN) {
        state.drop_act(Act::Run);
        state.drop_act(Act::Reach);
        state.drop_act(Act::Fetch);
    }
    engine.step(Event::Profiles(vec![profile(
        "tester",
        &["read", "shell", "network"],
        None,
        false,
    )]));
    let kids = spawned(&mut engine, "tester", "run the tests");
    let state = &engine.agents[&kids[0]];
    assert!(state.holds(Act::Read), "what it asked and the parent holds");
    assert!(!state.holds(Act::Run), "the parent does not hold shell");
    assert!(!state.holds(Act::Reach), "the parent holds no network");
}

#[test]
fn a_profile_that_asks_for_write_or_its_own_tree_gets_them_through_the_fleet_kernel() {
    let mut engine = started().with_own_trees();
    engine.step(Event::Profiles(vec![
        profile("writer", &["read", "write"], None, false),
        profile("isolated", &["read", "write", "shell"], None, true),
    ]));
    let isolated = spawned(&mut engine, "isolated", "edit apart");
    assert_eq!(isolated.len(), 1);
    assert!(matches!(engine.tree_of(isolated[0]), Some(Tree::Own(_))));
    assert!(engine.may_write(isolated[0]));
    assert!(
        engine.may_write(AgentId::MAIN),
        "its own tree lends nothing"
    );
    let mut engine = started();
    engine.step(Event::Profiles(vec![profile(
        "writer",
        &["read", "write"],
        None,
        false,
    )]));
    let writer = spawned(&mut engine, "writer", "edit")[0];
    assert!(engine.may_write(writer));
    assert_eq!(engine.tree_of(writer), Some(Tree::Shared));
    assert!(!engine.may_write(AgentId::MAIN), "the write was lent");
}

#[test]
fn an_undeclared_name_is_a_read_only_spawn_with_the_default_budget() {
    let mut engine = started();
    engine.step(Event::Profiles(vec![profile(
        "reviewer",
        &["read"],
        Some(3),
        false,
    )]));
    let kids = spawned(&mut engine, "stranger", "just read");
    assert_eq!(kids.len(), 1);
    assert!(!engine.may_write(kids[0]));
    assert_eq!(
        engine.agents[&kids[0]].budget.granted,
        writfold_core::native::budget::DEFAULT_FUEL
    );
}

#[test]
fn the_same_events_give_the_same_children() {
    let events = |engine: &mut Engine| {
        engine.step(Event::Profiles(vec![profile(
            "r",
            &["read"],
            Some(5),
            false,
        )]));
        let kids = spawned(engine, "r", "go");
        let state = &engine.agents[&kids[0]];
        (state.lacks.clone(), state.budget.granted)
    };
    let (mut a, mut b) = (started(), started());
    assert_eq!(events(&mut a), events(&mut b));
}

#[test]
fn a_profiles_skills_are_told_to_the_host_as_the_childs_own_loads() {
    let mut engine = started();
    let mut with_skills = profile("reviewer", &["read"], None, false);
    let mut rows = with_skills.rows.to_vec();
    rows.push(("skill:verify-claims".into(), "Check each claim.".into()));
    with_skills.rows = rows.into();
    engine.step(Event::Profiles(vec![with_skills]));
    let (shown, kids) = spawned_with(&mut engine, "reviewer", "check it");
    let loads: Vec<_> = (shown.iter())
        .filter_map(|command| match command {
            Command::Loaded { agent, skill } => Some((*agent, skill.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(loads, [(kids[0], "verify-claims")], "{shown:?}");
}

/// A profile naming what its child may ask the operator for (#552).
fn asking(id: &str, effects: &[&str]) -> Profile {
    let mut declared = profile(id, &["read", "ask"], None, false);
    declared.askable = acts_named(effects.iter().copied());
    declared
}

fn askable_of(engine: &mut Engine, args: &str) -> Vec<&'static str> {
    let (shown, kids) = spawned_with(engine, "asker", args);
    assert!(!kids.is_empty(), "{args}: {shown:?}");
    crate::profile::effect_names(&engine.agents[&kids[0]].askable)
}

#[test]
fn a_profiles_askable_is_the_childs_met_with_what_the_parent_may_ask() {
    let mut engine = started();
    engine.step(Event::Profiles(vec![asking(
        "asker",
        &["network", "shell"],
    )]));
    assert_eq!(askable_of(&mut engine, "go"), ["shell", "network"]);
    let mut engine = started();
    engine.step(Event::Profiles(vec![asking(
        "asker",
        &["network", "shell"],
    )]));
    if let Some(main) = engine.agents.get_mut(&AgentId::MAIN) {
        main.askable = acts_named(["network", "write"]).unwrap_or_default();
    }
    assert_eq!(askable_of(&mut engine, "go"), ["network"]);
}

#[test]
fn a_spawn_can_only_narrow_what_its_profile_allows() {
    let fresh = || {
        let mut engine = started();
        engine.step(Event::Profiles(vec![asking(
            "asker",
            &["network", "shell"],
        )]));
        engine
    };
    let narrowed = r#"{"task":"go","askable":["network","write"]}"#;
    assert_eq!(askable_of(&mut fresh(), narrowed), ["network"]);
    let widened = r#"{"task":"go","askable":["mail"]}"#;
    assert!(
        askable_of(&mut fresh(), widened).is_empty(),
        "a spawn widened its profile"
    );
}

/// What a child's context starts with is the profile's own bytes, shared by
/// every child of it, not a copy each (#532).
#[test]
fn children_of_one_profile_hold_the_same_start_bytes() {
    let mut engine = started();
    engine.step(Event::Profiles(vec![profile(
        "reviewer",
        &["read"],
        None,
        false,
    )]));
    let first = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![
            spawn_wanted("reviewer", "one"),
            spawn_wanted("reviewer", "two"),
        ],
    });
    let (commands, kids) = settle(&mut engine, first);
    assert_eq!(kids.len(), 2);
    let start = |kid: AgentId| {
        commands.iter().find_map(|command| match command {
            Command::Request { agent, released } if *agent == kid => {
                released.iter().find_map(|row| match row {
                    crate::event::Released::Start { rows, .. } => Some(rows.clone()),
                    _ => None,
                })
            }
            _ => None,
        })
    };
    let (one, two) = (start(kids[0]), start(kids[1]));
    assert!(one.is_some(), "a child starts from its profile's rows");
    assert!(
        matches!((&one, &two), (Some(a), Some(b)) if std::sync::Arc::ptr_eq(a, b)),
        "{one:?} {two:?}"
    );
}
