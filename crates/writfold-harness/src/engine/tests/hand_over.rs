//! Acceptance + replay tests for #1840 (hand-over to session / owner,
//! unified wake counter of 3 across tasks, handed-over turns, and outside
//! program mail, session-end stop, and open-goal waiting).
mod more;

use super::*;
use crate::{
    bus::Sender,
    drive::{Driver, Ports},
    event::{SessionWord, TaskConfig, TaskEvent, TaskView},
    mock::{Canned, MemoryJournal, MockPolicy, MockTools, Reply, ScriptedModel},
    port::ModelStep,
    replay::replay_in,
    tool::Coverage,
};
use writfold_core::native::{
    goal::{Event as GoalEvent, Who},
    task::How,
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

pub(super) fn check_replay(engine: &Engine, shown: &[View], journal: &MemoryJournal) {
    let fresh = Engine::with_limits(
        engine.limits.root_fuel,
        engine.limits.child_fuel,
        engine.limits.live,
    )
    .0;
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

fn bg_spawn(name: &str, args: &str) -> ModelStep {
    call_step("spawn", Kind::Spawn, name, args)
}

fn say_done(text: &str) -> Vec<ModelStep> {
    vec![ModelStep::Text(text.into()), ModelStep::Done]
}

#[test]
fn child_hands_grandchild_up_refund_returns_to_new_owner() {
    let (mut engine, _) = Engine::with_limits(50, 20, 8);
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![
            vec![bg_spawn("mid", "delegate down")],
            vec![call_step(
                "wait",
                Kind::Read,
                "main/mid/leaf",
                r#"{"handles":["main/mid/leaf"]}"#,
            )],
            say_done("Parent got leaf."),
        ],
    );
    model.script(
        AgentId(1),
        vec![
            vec![bg_spawn(
                "leaf",
                r#"{"task":"grandwork","background":true,"requests":8}"#,
            )],
            vec![call_step("hand_over", Kind::Read, "main/mid/leaf", "")],
            say_done("Handed up."),
        ],
    );
    model.script(
        AgentId(2),
        vec![
            vec![call_step("read", Kind::Read, "g.rs", "")],
            say_done("leaf-done"),
        ],
    );
    let (mut policy, mut tools, mut journal, mut driver) = (
        MockPolicy::default(),
        MockTools::default(),
        MemoryJournal::default(),
        Driver::default(),
    );
    tools.tools.push(canned("read", Kind::Read, "ok"));
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "nested".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    let shown = driver.settle(&mut engine, &mut ports, 10_000);
    assert!(driver.idle());
    check_replay(&engine, &shown, &journal);
    assert!(model.seen.iter().any(|(a, r)| *a == AgentId(1)
        && matches!(r, Released::Result { outcome, .. } if outcome.text.contains("handed over main/mid/leaf to main"))));
    assert!(model.seen.iter().any(|(a, r)| *a == AgentId::MAIN
        && matches!(r, Released::Result { outcome, .. } if outcome.text.contains("leaf-done"))));
    let main_b = engine.agents.get(&AgentId::MAIN).map(|s| s.budget);
    assert!(
        main_b.is_some_and(|b| b.live == 0 && b.reserved == 0),
        "{main_b:?}"
    );
    let spent: u64 = engine.agents.values().map(|s| s.life.requests_sent).sum();
    assert_eq!(main_b.map_or(0, |b| b.fuel) + spent, 50);
}

fn wake_driver() -> Driver {
    let mut driver = Driver::default();
    driver.push(Event::Task(TaskEvent::Configure(TaskConfig {
        on: true,
        wake: true,
        wakes: 3,
        ..TaskConfig::default()
    })));
    driver.push(Event::Task(TaskEvent::OutsideWakes(true)));
    driver
}

fn push_marked_task(driver: &mut Driver, id: u64) {
    driver.push(Event::Task(TaskEvent::Start {
        id,
        owner: AgentId::MAIN,
        marked: true,
        attended: false,
        command: "check".into(),
        why: "ci".into(),
        started_ms: 1,
    }));
    driver.push(Event::Task(TaskEvent::End {
        id,
        how: How::Exit {
            code: 0,
            whole: true,
        },
        ended_ms: 2,
    }));
}

fn push_program_mail(driver: &mut Driver, id: &str, text: &str) {
    driver.push(Event::OperatorMail {
        from: Sender::Program,
        id: Some(id.into()),
        to: AgentId::MAIN,
        text: text.into(),
    });
}

#[test]
fn unified_wake_counter_three_sources_blocks_fourth_and_after_stop_resets_on_prompt() {
    let (mut engine, _) = Engine::new();
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![
            vec![bg_spawn("bg", r#"{"task":"bg work","background":true}"#)],
            vec![call_step("hand_over", Kind::Read, "main/bg", "")],
            say_done("Initial."),
            say_done("Wake 1."),
            say_done("Wake 2."),
            say_done("Wake 3."),
            say_done("After reset."),
            say_done("Wake after reset."),
        ],
    );
    model.script(
        AgentId(1),
        vec![
            vec![call_step("read", Kind::Read, "a.rs", "")],
            say_done("bg-done"),
        ],
    );
    let (mut policy, mut tools, mut journal, mut driver) = (
        MockPolicy::default(),
        MockTools::default(),
        MemoryJournal::default(),
        wake_driver(),
    );
    tools.tools.push(canned("read", Kind::Read, "ok"));
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "first prompt".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    let mut shown = driver.settle(&mut engine, &mut ports, 10_000);
    push_marked_task(&mut driver, 1);
    shown.extend(driver.settle(&mut engine, &mut ports, 10_000));
    push_program_mail(&mut driver, "ext-1", "wake 3");
    shown.extend(driver.settle(&mut engine, &mut ports, 10_000));
    push_program_mail(&mut driver, "ext-2", "wake 4 blocked");
    let fourth = driver.settle(&mut engine, &mut ports, 10_000);
    assert!(
        fourth
            .iter()
            .any(|v| matches!(v, View::Task(TaskView::Held { wakes: 3, limit: 3 })))
    );
    assert!(
        !fourth
            .iter()
            .any(|v| matches!(v, View::TurnEnded { agent, .. } if *agent == AgentId::MAIN))
    );
    shown.extend(fourth);
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "reset".into(),
        blocks: Vec::new(),
    });
    shown.extend(driver.settle(&mut engine, &mut ports, 10_000));
    push_program_mail(&mut driver, "ext-3", "wake after reset");
    let after = driver.settle(&mut engine, &mut ports, 10_000);
    assert!(after.iter().any(|v| matches!(
        v,
        View::Task(TaskView::Woken {
            wake_num: Some(1),
            ..
        })
    )));
    shown.extend(after);
    check_replay(&engine, &shown, &journal);
}

#[test]
fn no_wake_after_operator_stop_and_open_goal_waits_for_handed_over_child() {
    let (mut engine, _) = Engine::new();
    let mut model = ScriptedModel::default();
    let park = vec![call_step(
        "wait",
        Kind::Read,
        "",
        r#"{"handles":[],"seconds":60}"#,
    )];
    model.script(
        AgentId::MAIN,
        vec![
            vec![bg_spawn("bg", r#"{"task":"work","background":true}"#)],
            vec![call_step("hand_over", Kind::Read, "main/bg", "")],
            say_done("Waiting under goal."),
            park.clone(),
        ],
    );
    model.script(AgentId(1), vec![park]);
    let (mut policy, tools, mut driver) =
        (MockPolicy::default(), MockTools::default(), wake_driver());
    driver.push(Event::Goal {
        who: Who::Operator,
        event: GoalEvent::Set {
            check: Some(1),
            requests: 20,
            stops: 5,
        },
    });
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "under goal".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    let _ = driver.settle(&mut engine, &mut ports, 10_000);
    assert_eq!(engine.session_presence().word, Some(SessionWord::Waiting));
    driver.push(Event::Goal {
        who: Who::Operator,
        event: GoalEvent::Finish { reached: true },
    });
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "stop me".into(),
        blocks: Vec::new(),
    });
    let _ = driver.settle(&mut engine, &mut ports, 10_000);
    driver.push(Event::Interrupt {
        agent: AgentId::MAIN,
    });
    let _ = driver.settle(&mut engine, &mut ports, 10_000);
    push_program_mail(&mut driver, "after-stop", "should not wake");
    let after = driver.settle(&mut engine, &mut ports, 10_000);
    assert!(
        !after
            .iter()
            .any(|v| matches!(v, View::TurnEnded { agent, .. } if *agent == AgentId::MAIN))
    );
}
