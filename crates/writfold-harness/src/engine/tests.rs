//! The demo session, end to end, with the properties the engine owes.
use super::*;
use crate::{
    drive::{Driver, Ports},
    mock::demo,
    turn::Ended,
};

// Test-only: the quality audit reads this file without its `cfg(test)` parent.
#[cfg(test)]
fn play() -> (
    Vec<View>,
    crate::mock::ScriptedModel,
    crate::mock::MockPolicy,
) {
    let (mut engine, _) = Engine::new();
    let (mut model, mut policy, tools) = (demo::model(), demo::policy(), demo::tools());
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: demo::PROMPT.to_owned(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
    };
    let shown = driver.settle(&mut engine, &mut ports, 10_000);
    assert!(driver.idle(), "the demo did not finish");
    assert_eq!(engine.phase(AgentId::MAIN), Some(Phase::Idle));
    (shown, model, policy)
}

#[test]
fn the_demo_ends_settled_for_the_child_and_then_the_parent() {
    let (shown, ..) = play();
    let ends: Vec<(AgentId, Ended)> = shown
        .iter()
        .filter_map(|view| match view {
            View::TurnEnded { agent, how } => Some((*agent, *how)),
            _ => None,
        })
        .collect();
    assert_eq!(
        ends,
        [
            (AgentId(1), Ended::Settled),
            (AgentId::MAIN, Ended::Settled)
        ]
    );
}

#[test]
fn every_started_call_was_judged_first_and_recorded_before_its_result() {
    let (shown, _, policy) = play();
    let started = shown
        .iter()
        .filter(|view| matches!(view, View::CallStarted { .. }))
        .count();
    let finished = shown
        .iter()
        .filter(|view| matches!(view, View::CallFinished { .. }))
        .count();
    let judged = policy
        .asked
        .iter()
        .filter(|(site, _)| matches!(site, Site::PreTool | Site::SubagentStart))
        .count();
    let recorded = policy
        .asked
        .iter()
        .filter(|(site, _)| matches!(site, Site::PostTool | Site::SubagentReturn))
        .count();
    // One edit was judged and refused, so it never started.
    assert_eq!(judged, started + 1);
    assert_eq!(started, finished);
    assert_eq!(recorded, finished);
}

#[test]
fn the_refused_edit_reaches_the_model_with_its_fix_and_no_result() {
    let (shown, model, _) = play();
    let refusals: Vec<&Released> = model
        .seen
        .iter()
        .map(|(_, row)| row)
        .filter(|row| matches!(row, Released::Refusal { .. }))
        .collect();
    assert_eq!(refusals.len(), 1);
    assert!(matches!(
        refusals[0],
        Released::Refusal { fix: Some(fix), .. } if fix == "read docs/rust.md"
    ));
    let refused = shown
        .iter()
        .filter(|view| {
            matches!(
                view,
                View::Refused {
                    site: Site::PreTool,
                    ..
                }
            )
        })
        .count();
    assert_eq!(refused, 1);
}

#[test]
fn every_released_result_carries_the_record_its_site_wrote() {
    let (_, model, _) = play();
    let results: Vec<&Outcome> = model
        .seen
        .iter()
        .filter_map(|(_, row)| match row {
            Released::Result { outcome, .. } => Some(outcome),
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 6);
    for outcome in results {
        assert!(outcome.receipt.record.is_some(), "{outcome:?}");
        assert!(outcome.trailer().contains("record=ledger:"));
    }
}

#[test]
fn a_blocked_stop_continues_the_turn_with_what_is_owed() {
    let (shown, model, _) = play();
    let blocked = shown
        .iter()
        .filter(|view| {
            matches!(
                view,
                View::Refused {
                    site: Site::Stop,
                    ..
                }
            )
        })
        .count();
    assert_eq!(blocked, 1);
    assert!(model.seen.iter().any(|(_, row)| matches!(
        row,
        Released::Note { source, text } if source == "stop" && text.contains("kb gate run unit")
    )));
}

#[test]
fn an_unanswered_site_refuses_at_its_deadline() {
    let (mut engine, _) = Engine::new();
    let main = AgentId::MAIN;
    engine.step(Event::Prompt {
        agent: main,
        text: "go".into(),
    });
    engine.step(Event::Verdict {
        agent: main,
        site: Site::PromptSubmit,
        call: None,
        verdict: crate::site::Verdict::pass(),
    });
    let asked = engine.step(Event::ModelCall {
        agent: main,
        tool: "run".into(),
        kind: Kind::Shell,
        subject: "cargo test".into(),
        args: String::new(),
    });
    assert!(matches!(
        asked.as_slice(),
        [Command::Consult {
            site: Site::PreTool,
            ..
        }]
    ));
    assert!(engine.step(Event::Tick { now_ms: 1_999 }).is_empty());
    let late = engine.step(Event::Tick { now_ms: 2_000 });
    assert!(
        !late
            .iter()
            .any(|command| matches!(command, Command::Dispatch { .. }))
    );
    assert!(matches!(late.last(), Some(Command::Request { released, .. }) if released.is_empty()));
    assert_eq!(engine.phase(main), Some(Phase::Model));
}

#[test]
fn a_verdict_for_another_call_or_site_changes_nothing() {
    let (mut engine, _) = Engine::new();
    let main = AgentId::MAIN;
    engine.step(Event::Prompt {
        agent: main,
        text: "go".into(),
    });
    let stray = engine.step(Event::Verdict {
        agent: main,
        site: Site::PreTool,
        call: Some(CallId(7)),
        verdict: crate::site::Verdict::pass(),
    });
    assert!(stray.is_empty());
    assert_eq!(engine.phase(main), Some(Phase::Opening));
}
