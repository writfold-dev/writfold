//! Additional #1839 lifecycle acceptance tests (background wait order,
//! foreground batch, turn-end nudge/out-of-requests, adopt closes resting,
//! and 8-unclosed cap).
use super::{call_step, canned, results_for, run_with_replay, say_done, verify_replay};
use crate::{
    drive::{Driver, Ports},
    engine::{
        Engine,
        lifecycle::{AgentState, working_children_in_session},
    },
    event::{Event, View},
    id::AgentId,
    mock::{MemoryJournal, MockPolicy, MockTools, ScriptedModel},
    port::ModelStep,
    tool::Kind,
};

#[test]
fn background_two_children_read_mail_wait_each_once_quicker_first() {
    let mut model = ScriptedModel::default();
    let wait_both = vec![call_step(
        "wait",
        Kind::Read,
        "main/fast, main/slow",
        r#"{"handles":["main/fast","main/slow"]}"#,
    )];
    model.script(
        AgentId::MAIN,
        vec![
            vec![
                call_step(
                    "spawn",
                    Kind::Spawn,
                    "fast",
                    r#"{"task":"be quick","background":true}"#,
                ),
                call_step(
                    "spawn",
                    Kind::Spawn,
                    "slow",
                    r#"{"task":"take two steps","background":true}"#,
                ),
            ],
            vec![
                call_step("read", Kind::Read, "a.rs", ""),
                call_step("mail", Kind::Mail, "main/slow", "hint"),
            ],
            wait_both.clone(),
            wait_both,
            say_done("Got both."),
        ],
    );
    model.script(AgentId(1), vec![say_done("fast-done")]);
    model.script(
        AgentId(2),
        vec![
            vec![call_step("read", Kind::Read, "b.rs", "")],
            say_done("slow-done"),
        ],
    );
    let (_, _, model, _) = run_with_replay(
        Engine::new().0,
        model,
        vec![Event::Prompt {
            agent: AgentId::MAIN,
            text: "work".into(),
            blocks: Vec::new(),
        }],
    );
    let seen = results_for(&model, AgentId::MAIN);
    assert_eq!(seen.iter().filter(|t| t.contains("fast-done")).count(), 1);
    assert_eq!(seen.iter().filter(|t| t.contains("slow-done")).count(), 1);
    assert!(
        seen.iter().position(|t| t.contains("fast-done"))
            < seen.iter().position(|t| t.contains("slow-done"))
    );
}

#[test]
fn four_foreground_spawns_and_wait_on_resting_answers_nothing() {
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![
            vec![
                call_step("spawn", Kind::Spawn, "a", "read a"),
                call_step("spawn", Kind::Spawn, "b", "read b"),
                call_step("spawn", Kind::Spawn, "c", "read c"),
                call_step("spawn", Kind::Spawn, "d", "read d"),
            ],
            vec![call_step(
                "wait",
                Kind::Read,
                "main/a",
                r#"{"handles":["main/a"]}"#,
            )],
            say_done("All four."),
        ],
    );
    for id in 1..=4 {
        model.script(
            AgentId(id),
            vec![
                vec![call_step("read", Kind::Read, "f.rs", "")],
                say_done(&format!("done-{id}")),
            ],
        );
    }
    let (_, _, model, _) = run_with_replay(
        Engine::new().0,
        model,
        vec![Event::Prompt {
            agent: AgentId::MAIN,
            text: "four".into(),
            blocks: Vec::new(),
        }],
    );
    assert!(
        results_for(&model, AgentId::MAIN)
            .iter()
            .any(|t| t.contains("nothing to wait for"))
    );
}

#[test]
fn turn_end_blocked_while_child_live_and_out_of_requests_closes_children() {
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![
            vec![call_step(
                "spawn",
                Kind::Spawn,
                "bg",
                r#"{"task":"run","background":true,"requests":3}"#,
            )],
            say_done("Trying to finish."),
            vec![call_step("read", Kind::Read, "x.rs", "")],
            say_done("Read child result."),
        ],
    );
    model.script(
        AgentId(1),
        vec![vec![
            ModelStep::Text("bg-progress".into()),
            call_step("wait", Kind::Read, "", r#"{"handles":[],"seconds":60}"#),
        ]],
    );
    let mut engine = Engine::with_limits(6, 3, 8).0;
    let (mut policy, mut tools, mut journal, mut driver) = (
        MockPolicy::default(),
        MockTools::default(),
        MemoryJournal::default(),
        Driver::default(),
    );
    tools.tools.push(canned("read", Kind::Read, "file-bytes"));
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "tight".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    let mut shown = driver.settle(&mut engine, &mut ports, 10_000);
    assert!(driver.idle());
    assert_eq!(working_children_in_session(&engine), 0);
    assert!(shown.iter().any(|v| matches!(v, View::OutOfRequests(_))));
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "next turn".into(),
        blocks: Vec::new(),
    });
    shown.extend(driver.settle(&mut engine, &mut ports, 10_000));
    assert!(driver.idle());
    verify_replay(&engine, &shown, &journal);
    let seen = results_for(&model, AgentId::MAIN);
    assert!(
        seen.iter()
            .any(|t| t.contains("cannot end turn while you still own live children: main/bg"))
    );
    let hits = seen
        .iter()
        .filter(|t| t.contains("ended main/bg turn 1 stopped") && t.contains("bg-progress"))
        .count();
    assert_eq!(hits, 1, "{seen:?}");
}

#[test]
fn own_tree_child_rests_continued_then_adopted_closes_and_refuses_mail() {
    let mut engine = Engine::new().0.with_own_trees();
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![
            vec![call_step(
                "spawn",
                Kind::Spawn,
                "worker",
                r#"{"task":"part 1","tree":"own"}"#,
            )],
            vec![call_step("mail", Kind::Mail, "main/worker", "part 2")],
            vec![call_step(
                "wait",
                Kind::Read,
                "main/worker",
                r#"{"handles":["main/worker"]}"#,
            )],
            vec![call_step("adopt", Kind::Write, "main/worker", "")],
            vec![call_step("mail", Kind::Mail, "main/worker", "too late")],
            say_done("Adopted."),
        ],
    );
    model.script(AgentId(1), vec![say_done("p1"), say_done("p2")]);
    let (mut policy, mut tools, mut driver) = (
        MockPolicy::default(),
        MockTools::default(),
        Driver::default(),
    );
    tools
        .tools
        .push(canned("adopt", Kind::Write, "adopted main/worker"));
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "own tree".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    let _ = driver.settle(&mut engine, &mut ports, 10_000);
    assert!(
        engine
            .agents
            .get(&AgentId(1))
            .is_some_and(|s| s.life.state == AgentState::Closed && s.finished)
    );
    let seen = results_for(&model, AgentId::MAIN);
    assert!(seen.iter().any(|t| t.contains("adopted main/worker")));
    assert!(seen.iter().any(|t| t.contains("has ended")));
}

#[test]
fn eight_unclosed_cap_refuses_ninth_with_stop_hint() {
    let mut model = ScriptedModel::default();
    let first_eight: Vec<ModelStep> = (0..8)
        .map(|i| call_step("spawn", Kind::Spawn, &format!("c{i}"), "hi"))
        .collect();
    model.script(
        AgentId::MAIN,
        vec![
            first_eight,
            vec![call_step("spawn", Kind::Spawn, "c8", "ninth")],
            vec![call_step("stop", Kind::Read, "main/c0", "")],
            vec![call_step("spawn", Kind::Spawn, "c8", "after stop")],
            say_done("Done."),
        ],
    );
    for id in 1..=9 {
        model.script(AgentId(id), vec![say_done("ok")]);
    }
    let (_, _, model, _) = run_with_replay(
        Engine::new().0,
        model,
        vec![Event::Prompt {
            agent: AgentId::MAIN,
            text: "cap".into(),
            blocks: Vec::new(),
        }],
    );
    assert!(
        results_for(&model, AgentId::MAIN)
            .iter()
            .any(|t| t.contains("close one first: stop main/c0"))
    );
}
