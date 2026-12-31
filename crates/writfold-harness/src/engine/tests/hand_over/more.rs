//! Additional #1840 hand-over acceptance tests (session wake, session-end
//! stop-and-tell, and ordinary outside mail non-waking).
use super::{call_step, canned, check_replay, say_done};
use crate::{
    bus::Sender,
    drive::{Driver, Ports},
    engine::{
        Engine,
        lifecycle::{AgentState, working_children_in_session},
    },
    event::{Event, Released, SessionWord, View},
    id::AgentId,
    mock::{MemoryJournal, MockPolicy, MockTools, ScriptedModel},
    port::ModelStep,
    tool::Kind,
    turn::Ended,
};

#[test]
fn hand_over_to_session_parent_ends_child_wakes_once() {
    let (mut engine, _) = Engine::new();
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![
            vec![call_step(
                "spawn",
                Kind::Spawn,
                "bg",
                r#"{"task":"work slowly","background":true}"#,
            )],
            vec![call_step("hand_over", Kind::Read, "main/bg", "")],
            say_done("Handed over, ending now."),
            say_done("Saw bg result."),
        ],
    );
    model.script(
        AgentId(1),
        vec![
            vec![call_step("read", Kind::Read, "a.rs", "")],
            vec![call_step("read", Kind::Read, "b.rs", "")],
            say_done("bg-final-result"),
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
        text: "delegate".into(),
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
    let main_ends = shown
        .iter()
        .filter(|v| matches!(v, View::TurnEnded { agent, .. } if *agent == AgentId::MAIN))
        .count();
    assert_eq!(main_ends, 2, "{shown:?}");
    let bg_notes = model
        .seen
        .iter()
        .filter(|(a, r)| {
            *a == AgentId::MAIN
                && matches!(r, Released::Note { text, .. } if text.contains("bg-final-result"))
        })
        .count();
    assert_eq!(bg_notes, 1, "handed-over result must arrive once");
}

#[test]
fn handed_over_child_at_session_end_is_stopped_and_told() {
    let (mut engine, _) = Engine::new();
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![
            vec![call_step(
                "spawn",
                Kind::Spawn,
                "bg",
                r#"{"task":"wait forever","background":true}"#,
            )],
            vec![call_step("hand_over", Kind::Read, "main/bg", "")],
            say_done("Done."),
        ],
    );
    model.script(
        AgentId(1),
        vec![vec![
            ModelStep::Text("partial words".into()),
            call_step("wait", Kind::Read, "", r#"{"handles":[],"seconds":60}"#),
        ]],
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
        text: "go".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    let mut shown = driver.settle(&mut engine, &mut ports, 10_000);
    let presence = engine.session_presence();
    assert_eq!(presence.word, Some(SessionWord::Waiting));
    assert!(presence.phrase.contains("main/bg"), "{presence:?}");
    driver.push(Event::SessionEnd {
        how: Some(Ended::Settled),
    });
    let at_end = driver.settle(&mut engine, &mut ports, 10_000);
    assert!(at_end.iter().any(|v| matches!(
        v,
        View::Notice { agent, text }
            if *agent == AgentId::MAIN
                && text.contains("ended main/bg")
                && text.contains("stopped")
                && text.contains("partial words")
    )));
    assert!(
        !at_end
            .iter()
            .any(|v| matches!(v, View::TurnEnded { agent, .. } if *agent == AgentId::MAIN))
    );
    shown.extend(at_end);
    check_replay(&engine, &shown, &journal);
    assert_eq!(working_children_in_session(&engine), 0);
    assert!(
        engine
            .agents
            .get(&AgentId(1))
            .is_some_and(|s| s.life.state == AgentState::Closed)
    );
}

#[test]
fn ordinary_mail_from_outside_never_starts_wake_turn_when_disabled() {
    let (mut engine, _) = Engine::new();
    let mut model = ScriptedModel::default();
    model.script(AgentId::MAIN, vec![say_done("Done.")]);
    let (mut policy, tools, mut driver) = (
        MockPolicy::default(),
        MockTools::default(),
        Driver::default(),
    );
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    let _ = driver.settle(&mut engine, &mut ports, 10_000);
    driver.push(Event::OperatorMail {
        from: Sender::Program,
        id: Some("m1".into()),
        to: AgentId::MAIN,
        text: "ordinary mail".into(),
    });
    let after = driver.settle(&mut engine, &mut ports, 10_000);
    assert!(after.iter().any(|v| matches!(v, View::MailBounced { .. })));
    assert!(!after.iter().any(|v| matches!(v, View::TurnEnded { .. })));
}
