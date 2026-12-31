//! Acceptance + replay tests for #1839 (rest, continue, background spawn,
//! `wait` on a set, `stop`, lent-for-a-turn, turn-end discipline, 8-child cap).
mod more;

use super::*;
use crate::{
    drive::{Driver, Ports},
    engine::lifecycle::AgentState,
    mock::{Canned, MemoryJournal, MockPolicy, MockTools, Reply, ScriptedModel},
    port::ModelStep,
    replay::replay_in,
    tool::Coverage,
};

pub(super) fn canned(name: &'static str, kind: Kind, text: &'static str) -> Canned {
    Canned {
        name,
        kind,
        replies: vec![Reply {
            subject: "",
            progress: &[],
            text,
            source: "mock",
            coverage: Coverage::Whole,
        }],
    }
}

pub(super) fn call_step(tool: &str, kind: Kind, subject: &str, args: &str) -> ModelStep {
    ModelStep::Call {
        tool: tool.into(),
        kind,
        subject: subject.into(),
        args: args.into(),
    }
}

pub(super) fn verify_replay(engine: &Engine, shown: &[View], journal: &MemoryJournal) {
    let mut fresh = Engine::with_limits(
        engine.limits.root_fuel,
        engine.limits.child_fuel,
        engine.limits.live,
    )
    .0;
    if engine.own_trees {
        fresh = fresh.with_own_trees();
    }
    let mut replay_model = ScriptedModel::default();
    let (_, cmds) = replay_in(fresh, Vec::new(), journal.events.clone(), &mut replay_model);
    let replayed: Vec<&View> = cmds
        .iter()
        .filter_map(|c| match c {
            Command::Show(v) => Some(v),
            _ => None,
        })
        .collect();
    let shown_engine: Vec<&View> = shown
        .iter()
        .filter(|v| !matches!(v, View::Owes { .. }))
        .collect();
    assert_eq!(shown_engine, replayed, "journal replay views diverged");
}

pub(super) fn run_with_replay(
    mut engine: Engine,
    mut model: ScriptedModel,
    events: Vec<Event>,
) -> (Engine, Vec<View>, ScriptedModel, MemoryJournal) {
    let mut policy = MockPolicy::default();
    let mut tools = MockTools::default();
    tools.tools.push(canned("read", Kind::Read, "file-bytes"));
    let mut journal = MemoryJournal::default();
    let mut driver = Driver::default();
    for ev in events {
        driver.push(ev);
    }
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    let shown = driver.settle(&mut engine, &mut ports, 10_000);
    assert!(driver.idle(), "driver did not settle");
    verify_replay(&engine, &shown, &journal);
    (engine, shown, model, journal)
}

pub(super) fn results_for(model: &ScriptedModel, agent: AgentId) -> Vec<String> {
    model
        .seen
        .iter()
        .filter(|(a, _)| *a == agent)
        .filter_map(|(_, row)| match row {
            Released::Result { outcome, .. } => Some(outcome.text.clone()),
            Released::Note { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

pub(super) fn say_done(text: &str) -> Vec<ModelStep> {
    vec![ModelStep::Text(text.into()), ModelStep::Done]
}

#[test]
fn two_mails_before_result_told_both_returned_no_turn_starts() {
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![
            vec![call_step(
                "spawn",
                Kind::Spawn,
                "quick",
                r#"{"task":"finish fast","background":true}"#,
            )],
            vec![
                call_step("mail", Kind::Mail, "main/quick", "steer 1"),
                call_step("mail", Kind::Mail, "main/quick", "steer 2"),
            ],
            say_done("Read result."),
        ],
    );
    model.script(AgentId(1), vec![say_done("early-done")]);
    let (engine, _, model, _) = run_with_replay(
        Engine::new().0,
        model,
        vec![Event::Prompt {
            agent: AgentId::MAIN,
            text: "go".into(),
            blocks: Vec::new(),
        }],
    );
    assert_eq!(
        engine.agents.get(&AgentId(1)).map(|s| s.life.turn_num),
        Some(1)
    );
    let seen = results_for(&model, AgentId::MAIN);
    let refused = seen
        .iter()
        .filter(|t| t.contains("its turn ended before this was read"))
        .count();
    assert_eq!(refused, 2, "{seen:?}");
    assert_eq!(seen.iter().filter(|t| t.contains("early-done")).count(), 1);
}

fn pump_and_steer_while_waiting(
    driver: &mut Driver,
    engine: &mut Engine,
    ports: &mut Ports<'_>,
    steer_text: &str,
) -> Vec<View> {
    let mut shown = Vec::new();
    for _ in 0..200 {
        let Some(views) = driver.pump(engine, ports) else {
            break;
        };
        shown.extend(views);
        if engine
            .agents
            .get(&AgentId::MAIN)
            .is_some_and(|s| s.life.waiting_call.is_some())
        {
            driver.push(Event::Prompt {
                agent: AgentId::MAIN,
                text: steer_text.into(),
                blocks: Vec::new(),
            });
            break;
        }
    }
    shown.extend(driver.settle(engine, ports, 10_000));
    shown
}

#[test]
fn operator_prompt_while_background_child_works_conserves_fuel_and_keeps_child_requests() {
    let mut model = ScriptedModel::default();
    let wait_bg = vec![call_step(
        "wait",
        Kind::Read,
        "main/bg",
        r#"{"handles":["main/bg"]}"#,
    )];
    model.script(
        AgentId::MAIN,
        vec![
            vec![call_step(
                "spawn",
                Kind::Spawn,
                "bg",
                r#"{"task":"bg work","background":true,"requests":3}"#,
            )],
            wait_bg.clone(),
            vec![call_step("read", Kind::Read, "a.rs", "")],
            vec![call_step("read", Kind::Read, "b.rs", "")],
            wait_bg,
            say_done("All done."),
        ],
    );
    model.script(
        AgentId(1),
        vec![
            vec![call_step("read", Kind::Read, "c.rs", "")],
            vec![call_step("read", Kind::Read, "d.rs", "")],
            say_done("bg-finished"),
        ],
    );
    let mut engine = Engine::with_limits(6, 3, 8).0;
    let (mut policy, mut tools, mut journal, mut driver) = (
        MockPolicy::default(),
        MockTools::default(),
        MemoryJournal::default(),
        Driver::default(),
    );
    tools.tools.push(canned("read", Kind::Read, "ok"));
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "start".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    let shown = pump_and_steer_while_waiting(&mut driver, &mut engine, &mut ports, "keep going");
    assert!(driver.idle());
    verify_replay(&engine, &shown, &journal);
    let main_b = engine.agents.get(&AgentId::MAIN).map(|s| s.budget);
    assert!(
        main_b.is_some_and(|b| b.live == 0 && b.reserved == 0),
        "{main_b:?}"
    );
    let spent: u64 = engine.agents.values().map(|s| s.life.requests_sent).sum();
    assert_eq!(
        main_b.map_or(0, |b| b.fuel) + spent,
        main_b.map_or(0, |b| b.granted)
    );
    assert!(
        results_for(&model, AgentId::MAIN)
            .iter()
            .any(|t| t.contains("bg-finished"))
    );
}

#[test]
fn non_owner_cannot_stop_or_wait_for_another_agents_child() {
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![
            vec![
                call_step(
                    "spawn",
                    Kind::Spawn,
                    "a",
                    r#"{"task":"wait","background":true}"#,
                ),
                call_step("spawn", Kind::Spawn, "b", "try to meddle"),
            ],
            vec![call_step("stop", Kind::Read, "main/a", "")],
            say_done("Done."),
        ],
    );
    model.script(
        AgentId(1),
        vec![vec![call_step(
            "wait",
            Kind::Read,
            "",
            r#"{"handles":[],"seconds":60}"#,
        )]],
    );
    model.script(
        AgentId(2),
        vec![
            vec![
                call_step("stop", Kind::Read, "main/a", ""),
                call_step("wait", Kind::Read, "main/a", r#"{"handles":["main/a"]}"#),
            ],
            say_done("Blocked."),
        ],
    );
    let (_, _, model, _) = run_with_replay(
        Engine::new().0,
        model,
        vec![Event::Prompt {
            agent: AgentId::MAIN,
            text: "isolate".into(),
            blocks: Vec::new(),
        }],
    );
    let b_seen = results_for(&model, AgentId(2));
    assert!(
        b_seen
            .iter()
            .any(|t| t.contains("only the owner may stop main/a"))
    );
    assert!(
        b_seen
            .iter()
            .any(|t| t.contains("only the owner may wait for a handle"))
    );
}

#[test]
fn child_asks_question_parent_continues_conversation_preserved() {
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![
            vec![call_step("spawn", Kind::Spawn, "helper", "check it")],
            vec![call_step("mail", Kind::Mail, "main/helper", "use 42")],
            vec![call_step(
                "wait",
                Kind::Read,
                "main/helper",
                r#"{"handles":["main/helper"]}"#,
            )],
            say_done("Done."),
        ],
    );
    model.script(
        AgentId(1),
        vec![say_done("Which value?"), say_done("Applied 42.")],
    );
    let (engine, _, model, _) = run_with_replay(
        Engine::new().0,
        model,
        vec![Event::Prompt {
            agent: AgentId::MAIN,
            text: "ask helper".into(),
            blocks: Vec::new(),
        }],
    );
    assert!(
        engine
            .agents
            .get(&AgentId(1))
            .is_some_and(|s| s.life.state == AgentState::Resting && s.life.turn_num == 2)
    );
    let prompts = model
        .seen
        .iter()
        .filter(|(a, r)| *a == AgentId(1) && matches!(r, Released::Prompt { .. }))
        .count();
    assert_eq!(prompts, 2);
    let main_seen = results_for(&model, AgentId::MAIN);
    assert!(main_seen.iter().any(|t| t.contains("started turn 2")));
    assert!(main_seen.iter().any(|t| t.contains("Applied 42.")));
}
