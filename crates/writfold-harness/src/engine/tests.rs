//! The demo session, end to end, with the properties the engine owes.
use super::*;
use crate::{
    drive::{Driver, Ports},
    mock::demo,
    tool::{Kind, Status},
    turn::Ended,
};

mod adopt;
mod any_order;
mod approvals;
mod ask;
mod askable;
mod batch;
mod cancel;
mod carried;
mod children;
mod compact;
mod failures;
mod fleet;
mod gate_reach;
mod grants;
mod mail;
mod modes;
mod profiles;
mod provider;
mod publish_reach;
mod question;
mod resume;
mod rungs;
mod session;
mod steer;
mod wayout;
mod web_reach;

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
        journal: None,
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
    assert_eq!(results.len(), 7);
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

/// The wait a set of commands asked a site under.
// Test-only: the quality audit reads this file without its `cfg(test)` parent.
#[cfg(test)]
fn asked(commands: &[Command]) -> Option<Consult> {
    commands.iter().find_map(|command| match command {
        Command::Consult { consult, .. } => Some(*consult),
        _ => None,
    })
}

/// The wait a site was asked under; a missing consult fails the test.
#[cfg(test)]
fn must(wait: Option<Consult>, why: &str) -> Consult {
    assert!(wait.is_some(), "{why}");
    wait.unwrap_or(Consult(0))
}

/// A prompt to the main agent, and the wait its prompt-submit site is in.
#[cfg(test)]
fn prompted(engine: &mut Engine) -> Option<Consult> {
    asked(&engine.step(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
    }))
}

#[cfg(test)]
fn answer(site: Site, consult: Consult, verdict: crate::site::Verdict) -> Event {
    Event::Verdict {
        agent: AgentId::MAIN,
        site,
        consult,
        call: None,
        verdict,
    }
}

#[test]
fn an_unanswered_site_refuses_at_its_deadline() {
    let (mut engine, _) = Engine::new();
    let main = AgentId::MAIN;
    let opening = must(prompted(&mut engine), "the prompt was not judged");
    engine.step(answer(
        Site::PromptSubmit,
        opening,
        crate::site::Verdict::pass(),
    ));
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
    // The model is told its call was refused, as the call's result.
    assert!(matches!(
        late.last(),
        Some(Command::Request { released, .. })
            if matches!(released.as_slice(), [Released::Refusal { .. }])
    ));
    assert_eq!(engine.phase(main), Some(Phase::Model));
}

#[test]
fn a_verdict_for_another_call_or_site_changes_nothing() {
    let (mut engine, _) = Engine::new();
    let main = AgentId::MAIN;
    let opening = must(prompted(&mut engine), "the prompt was not judged");
    let stray = engine.step(Event::Verdict {
        agent: main,
        site: Site::PreTool,
        consult: opening,
        call: Some(CallId(7)),
        verdict: crate::site::Verdict::pass(),
    });
    assert!(stray.is_empty());
    assert_eq!(engine.phase(main), Some(Phase::Opening(opening)));
}

/// spec/HarnessSite.tla's `AsShipped` trace (#465): a prompt waits at
/// prompt-submit and is interrupted, a second prompt is submitted, and the
/// late pass for the first must not open the second turn.
#[test]
fn a_late_prompt_verdict_does_not_open_the_next_turn() {
    let (mut engine, _) = Engine::new();
    let main = AgentId::MAIN;
    let first = must(prompted(&mut engine), "the first prompt was not judged");
    engine.step(Event::Interrupt { agent: main });
    let second = must(prompted(&mut engine), "the second prompt was not judged");
    assert_ne!(first, second);
    let late = engine.step(answer(
        Site::PromptSubmit,
        first,
        crate::site::Verdict::pass(),
    ));
    assert!(late.is_empty(), "{late:?}");
    assert_eq!(engine.phase(main), Some(Phase::Opening(second)));
    let now = engine.step(answer(
        Site::PromptSubmit,
        second,
        crate::site::Verdict::pass(),
    ));
    assert!(matches!(now.last(), Some(Command::Request { .. })));
}

/// The late stop answer: a refused stop continues the turn, the model ends
/// it again, and the first stop consult's late pass must not settle it.
#[test]
fn a_late_stop_verdict_does_not_settle_the_next_stop() {
    let (mut engine, _) = Engine::new();
    let main = AgentId::MAIN;
    let opening = must(prompted(&mut engine), "the prompt was not judged");
    engine.step(answer(
        Site::PromptSubmit,
        opening,
        crate::site::Verdict::pass(),
    ));
    let first = must(
        asked(&engine.step(Event::ModelDone { agent: main })),
        "the stop was not judged",
    );
    let refused = crate::site::Verdict::deny("owed: gate unit", "kb gate run unit");
    engine.step(answer(Site::Stop, first, refused));
    assert_eq!(engine.phase(main), Some(Phase::Model));
    let second = must(
        asked(&engine.step(Event::ModelDone { agent: main })),
        "the second stop was not judged",
    );
    let late = engine.step(answer(Site::Stop, first, crate::site::Verdict::pass()));
    assert!(late.is_empty(), "{late:?}");
    assert_eq!(engine.phase(main), Some(Phase::Stopping(second)));
}

/// What a refused stop owed is kept for the report and cleared by a stop
/// that passes (#725).
#[test]
fn a_refused_stop_keeps_what_it_owed_until_one_passes() {
    let (mut engine, _) = Engine::new();
    let main = AgentId::MAIN;
    let opening = must(prompted(&mut engine), "the prompt was not judged");
    engine.step(answer(
        Site::PromptSubmit,
        opening,
        crate::site::Verdict::pass(),
    ));
    let first = must(
        asked(&engine.step(Event::ModelDone { agent: main })),
        "the stop was not judged",
    );
    let refused = crate::site::Verdict::deny("owed: gate unit", "kb gate run unit");
    engine.step(answer(Site::Stop, first, refused));
    let owed = engine.agents.get(&main).and_then(|s| s.owed.clone());
    assert_eq!(owed.as_deref(), Some("kb gate run unit"));
    let second = must(
        asked(&engine.step(Event::ModelDone { agent: main })),
        "the second stop was not judged",
    );
    engine.step(answer(Site::Stop, second, crate::site::Verdict::pass()));
    assert_eq!(engine.agents.get(&main).and_then(|s| s.owed.clone()), None);
}

/// A call interrupted while it ran is closed as uncertain, never as done
/// (#467).
#[test]
fn an_interrupted_running_call_is_reported_uncertain() {
    let (mut engine, _) = Engine::new();
    let main = AgentId::MAIN;
    let opening = must(prompted(&mut engine), "the prompt was not judged");
    engine.step(answer(
        Site::PromptSubmit,
        opening,
        crate::site::Verdict::pass(),
    ));
    let judged = must(
        asked(&engine.step(Event::ModelCall {
            agent: main,
            tool: "run".into(),
            kind: Kind::Shell,
            subject: "cargo test".into(),
            args: String::new(),
        })),
        "the call was not judged",
    );
    let call = CallId(1);
    let dispatched = engine.step(Event::Verdict {
        agent: main,
        site: Site::PreTool,
        consult: judged,
        call: Some(call),
        verdict: crate::site::Verdict::pass(),
    });
    assert!(
        (dispatched.iter()).any(|command| matches!(command, Command::Dispatch { .. })),
        "{dispatched:?}"
    );
    let stopped = engine.step(Event::Interrupt { agent: main });
    let trailers: Vec<&str> = (stopped.iter())
        .filter_map(|command| match command {
            Command::Show(View::CallFinished {
                call: id,
                status: Status::Error,
                trailer,
                ..
            }) if *id == call => Some(trailer.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(trailers, [UNCERTAIN]);
    assert!(stopped.iter().any(|command| matches!(
        command,
        Command::Show(View::TurnEnded {
            how: Ended::Interrupted,
            ..
        })
    )));
}

/// The stop site is asked with the turn's text, for its draft (#467).
#[test]
fn the_stop_site_is_asked_with_the_turn_s_text() {
    let (mut engine, _) = Engine::new();
    let main = AgentId::MAIN;
    let opening = must(prompted(&mut engine), "the prompt was not judged");
    engine.step(answer(
        Site::PromptSubmit,
        opening,
        crate::site::Verdict::pass(),
    ));
    engine.step(Event::ModelText {
        agent: main,
        text: "All checked.".into(),
    });
    let ending = engine.step(Event::ModelDone { agent: main });
    let said: Vec<Option<&str>> = (ending.iter())
        .filter_map(|command| match command {
            Command::Consult {
                site: Site::Stop,
                said,
                ..
            } => Some(said.as_deref()),
            _ => None,
        })
        .collect();
    assert_eq!(said, [Some("All checked.")]);
}
