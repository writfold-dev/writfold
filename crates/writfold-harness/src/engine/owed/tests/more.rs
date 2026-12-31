//! Owed steps allowed once by the operator (#1702): child propagation,
//! session resume, and multiple rules in one turn.
use super::*;
use crate::{event::Command, mock::MemoryJournal, replay};

#[test]
fn child_owed_step_is_named_in_report_and_propagates_to_parent() {
    let (mut engine, _) = Engine::new();
    let child = AgentId(1);
    let mut model = ScriptedModel::default();
    model.script(
        MAIN,
        vec![
            vec![ModelStep::Call {
                tool: "spawn".into(),
                kind: Kind::Spawn,
                subject: "worker".into(),
                args: r#"{"task":"edit src","write":true,"askable":["write"]}"#.into(),
            }],
            vec![ModelStep::Done],
        ],
    );
    model.script(
        child,
        vec![
            vec![edit_call()],
            vec![edit_call()],
            vec![edit_call()],
            vec![ModelStep::Done],
        ],
    );
    let mut policy = EscalatingPolicy::new(vec![guide_rule()]);
    let set = tools();
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: MAIN,
        text: "delegate".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &set,
        journal: None,
    };
    let shown = drive_answering(&mut engine, &mut driver, &mut ports, Answer::Once);
    assert_eq!(last_end(&shown, child), Some(Ended::Unsettled));
    assert_eq!(last_end(&shown, MAIN), Some(Ended::Unsettled));
    assert_eq!(
        last_owes(&shown, MAIN),
        Some(Some("read docs/guide.md, allowed once by you"))
    );
    let report = model.seen.iter().find_map(|(who, row)| match row {
        crate::event::Released::Result { outcome, .. } if *who == MAIN => {
            Some(outcome.text.as_str())
        }
        _ => None,
    });
    let report = report.unwrap_or_default();
    assert!(
        report.contains("read docs/guide.md, allowed once by you"),
        "child report did not name owed step: {report}"
    );
}

#[test]
fn resumed_session_remembers_owed_step_and_clears_when_met() {
    let (mut engine, _) = Engine::new();
    let mut model = ScriptedModel::default();
    model.script(
        MAIN,
        vec![
            vec![edit_call()],
            vec![edit_call()],
            vec![edit_call()],
            vec![ModelStep::Done],
        ],
    );
    let mut policy = EscalatingPolicy::new(vec![guide_rule()]);
    let set = tools();
    let mut journal = MemoryJournal::default();
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: MAIN,
        text: "turn 1".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &set,
        journal: Some(&mut journal),
    };
    let _ = drive_answering(&mut engine, &mut driver, &mut ports, Answer::Once);

    let (mut resumed, commands) = replay::replay(journal.events.clone());
    assert!(!resumed.owed_settled(MAIN));
    assert!(commands.iter().any(|cmd| matches!(
        cmd,
        Command::Show(View::Owes { agent, what: Some(text) })
            if *agent == MAIN && text.contains("read docs/guide.md, allowed once by you")
    )));
    resumed.step(Event::Resumed);
    assert!(!resumed.owed_settled(MAIN));

    let mut model2 = ScriptedModel::default();
    model2.script(MAIN, vec![vec![read_guide()], vec![ModelStep::Done]]);
    let mut driver2 = Driver::default();
    driver2.push(Event::Prompt {
        agent: MAIN,
        text: "meet it after resume".into(),
        blocks: Vec::new(),
    });
    let mut ports2 = Ports {
        model: &mut model2,
        policy: &mut policy,
        tools: &set,
        journal: None,
    };
    let after = driver2.settle(&mut resumed, &mut ports2, 200);
    assert_eq!(last_end(&after, MAIN), Some(Ended::Settled));
    assert_eq!(last_owes(&after, MAIN), Some(None));
    assert!(resumed.owed_settled(MAIN));
}

#[test]
fn several_owed_steps_from_different_rules_are_each_named() {
    let (mut engine, _) = Engine::new();
    let mut model = ScriptedModel::default();
    let second_edit = ModelStep::Call {
        tool: "edit".into(),
        kind: Kind::Write,
        subject: "tests/t.rs".into(),
        args: String::new(),
    };
    model.script(
        MAIN,
        vec![
            vec![edit_call()],
            vec![edit_call()],
            vec![edit_call()],
            vec![second_edit.clone()],
            vec![second_edit.clone()],
            vec![second_edit],
            vec![ModelStep::Done],
        ],
    );
    let second_rule = MockOwed {
        site: Site::PreTool,
        agent: None,
        kind: Some(Kind::Write),
        subject: "tests/",
        until: "read docs/tests.md",
        reason: "read docs/tests.md first",
        fix: "read docs/tests.md",
        rule: None,
    };
    let mut policy = EscalatingPolicy::new(vec![guide_rule(), second_rule]);
    let set = tools();
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: MAIN,
        text: "two rules".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &set,
        journal: None,
    };
    let shown = drive_answering(&mut engine, &mut driver, &mut ports, Answer::Once);
    assert_eq!(last_end(&shown, MAIN), Some(Ended::Unsettled));
    let owes = last_owes(&shown, MAIN).flatten().unwrap_or_default();
    assert!(
        owes.contains("read docs/guide.md, allowed once by you"),
        "{owes}"
    );
    assert!(
        owes.contains("read docs/tests.md, allowed once by you"),
        "{owes}"
    );
}
