//! The `ask` tool (#549), seen through the engine: judged at pre-tool,
//! raised on the operator queue, answered by the operator, recorded and
//! released like any result; a malformed call is refused whole.
use super::batch::{started, waits};
use super::children::pass;
use crate::engine::Engine;
use crate::event::{Command, Event, Released, View, Wanted};
use crate::id::{AgentId, RequestId};
use crate::question::{Choice, Question};
use crate::replay;
use crate::site::{Site, Verdict};
use crate::tool::{Coverage, Kind, Status};
use writfold_core::guard::Decision;

const MAIN: AgentId = AgentId::MAIN;

fn question(many: bool, typed: bool) -> Question {
    Question {
        text: "Which default should the loader fall back to?".into(),
        options: vec![
            ("1 ms".into(), "as fast as the clock".into()),
            ("5 ms, and 50 ms in tests".into(), "the old default".into()),
            ("50 ms".into(), "slow and safe".into()),
        ],
        many,
        typed,
        grant: false,
        claim: false,
    }
}

fn wanted(q: &Question) -> Wanted {
    Wanted {
        wants: None,
        unread: false,
        net: false,
        shows: Vec::new(),
        commit: None,
        tool: "ask".into(),
        kind: Kind::Ask,
        subject: q.text.clone(),
        args: q.encode(),
    }
}

/// The model asks; the site passes the call at pre-tool. What the engine
/// then commanded.
fn asked(engine: &mut Engine, q: &Question) -> Vec<Command> {
    let out = engine.step(Event::ModelCalls {
        agent: MAIN,
        calls: vec![wanted(q)],
    });
    let mut all = Vec::new();
    for (agent, site, consult, call) in waits(&out) {
        all.extend(engine.step(pass(agent, site, consult, call)));
    }
    all
}

fn shown(commands: &[Command]) -> Vec<RequestId> {
    (commands.iter())
        .filter_map(|command| match command {
            Command::Ask { request, .. } => Some(*request),
            _ => None,
        })
        .collect()
}

/// What the model was given for the call, once the answer was recorded.
fn released(engine: &mut Engine, out: &[Command]) -> Vec<Released> {
    let mut given = Vec::new();
    for (agent, site, consult, call) in waits(out) {
        for command in engine.step(pass(agent, site, consult, call)) {
            if let Command::Request { released, .. } = command {
                given.extend(released);
            }
        }
    }
    given
}

/// The released result's text and status; empty and `Lost` when none was.
fn result_text(given: &[Released]) -> (&str, Status) {
    (given.iter())
        .find_map(|item| match item {
            Released::Result { outcome, .. } => Some((outcome.text.as_str(), outcome.status)),
            _ => None,
        })
        .unwrap_or(("", Status::Lost))
}

#[test]
fn a_question_is_raised_on_the_queue_and_dispatches_nothing() {
    let mut engine = started();
    let out = asked(&mut engine, &question(false, true));
    assert_eq!(shown(&out), [RequestId(1)]);
    assert_eq!(engine.waiting(), [RequestId(1)]);
    assert!(!out.iter().any(|c| matches!(c, Command::Dispatch { .. })));
    let view = out.iter().find_map(|c| match c {
        Command::Show(View::Asked { question, .. }) => question.clone(),
        _ => None,
    });
    assert_eq!(
        view,
        Some(question(false, true)),
        "the box is told the options"
    );
}

#[test]
fn a_single_choice_is_the_calls_result_with_a_trailer() {
    let mut engine = started();
    asked(&mut engine, &question(false, true));
    let out = engine.step(Event::OperatorChose {
        request: RequestId(1),
        choice: Choice::Picks(vec![2]),
    });
    let given = released(&mut engine, &out);
    let (text, status) = result_text(&given);
    assert_eq!(status, Status::Ok);
    assert!(text.starts_with("answered by the operator: 2. 5 ms, and 50 ms in tests"));
    assert!(text.contains("# answered=operator choice=2/3 source=operator:ask#1"));
    assert!(engine.waiting().is_empty());
}

#[test]
fn several_choices_and_a_typed_answer_are_given_whole() {
    let mut engine = started();
    asked(&mut engine, &question(true, true));
    let out = engine.step(Event::OperatorChose {
        request: RequestId(1),
        choice: Choice::Picks(vec![1, 3]),
    });
    let given = released(&mut engine, &out);
    let (text, _) = result_text(&given);
    assert!(text.contains("1. 1 ms; 3. 50 ms"), "{text}");

    let mut engine = started();
    asked(&mut engine, &question(false, true));
    let out = engine.step(Event::OperatorChose {
        request: RequestId(1),
        choice: Choice::Typed("use 7 ms".into()),
    });
    let given = released(&mut engine, &out);
    let (text, _) = result_text(&given);
    assert!(text.starts_with("answered by the operator, who wrote: use 7 ms"));
}

#[test]
fn esc_dismisses_and_it_is_not_an_interrupt() {
    let mut engine = started();
    asked(&mut engine, &question(false, true));
    let out = engine.step(Event::OperatorChose {
        request: RequestId(1),
        choice: Choice::Dismissed,
    });
    let given = released(&mut engine, &out);
    let (text, status) = result_text(&given);
    assert_eq!(text, "unanswered: dismissed by the operator");
    assert_eq!(status, Status::Ok);
}

#[test]
fn a_choice_that_was_not_offered_is_not_recorded() {
    let mut engine = started();
    asked(&mut engine, &question(false, false));
    for bad in [
        Choice::Picks(vec![4]),
        Choice::Picks(vec![]),
        Choice::Picks(vec![1, 2]),
        Choice::Typed("mine".into()),
    ] {
        let out = engine.step(Event::OperatorChose {
            request: RequestId(1),
            choice: bad,
        });
        assert!(out.is_empty(), "taken: {out:?}");
        assert_eq!(engine.waiting(), [RequestId(1)], "the request stays open");
    }
    let wrong = engine.step(Event::OperatorChose {
        request: RequestId(9),
        choice: Choice::Picks(vec![1]),
    });
    assert!(wrong.is_empty(), "another request's answer: {wrong:?}");
}

/// A question behind another is answered first: its call gets the answer
/// and the one in front stays open.
#[test]
fn a_question_behind_another_takes_its_own_answer() {
    let mut engine = started();
    let out = engine.step(Event::ModelCalls {
        agent: MAIN,
        calls: vec![
            wanted(&question(false, true)),
            wanted(&question(false, true)),
        ],
    });
    for (agent, site, consult, call) in waits(&out) {
        engine.step(pass(agent, site, consult, call));
    }
    assert_eq!(engine.waiting(), [RequestId(1), RequestId(2)]);
    let out = engine.step(Event::OperatorChose {
        request: RequestId(2),
        choice: Choice::Picks(vec![2]),
    });
    assert!(!out.is_empty(), "the second was not taken");
    assert_eq!(engine.waiting(), [RequestId(1)]);
}

#[test]
fn a_malformed_question_is_refused_whole() {
    let mut engine = started();
    let mut q = question(false, true);
    q.options.truncate(1);
    let out = asked(&mut engine, &q);
    assert!(shown(&out).is_empty(), "nothing was asked: {out:?}");
    let given = released(&mut engine, &out);
    let (text, status) = result_text(&given);
    assert_eq!(status, Status::Error);
    assert!(text.starts_with("ask: an ask needs"), "{text}");
}

#[test]
fn a_rule_that_denies_ask_keeps_the_question_from_the_operator() {
    let mut engine = started();
    let out = engine.step(Event::ModelCalls {
        agent: MAIN,
        calls: vec![wanted(&question(false, true))],
    });
    let mut all = Vec::new();
    for (agent, site, consult, call) in waits(&out) {
        all.extend(engine.step(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: Verdict {
                decision: Decision::Deny.into(),
                reason: "no questions".into(),
                ..Verdict::pass()
            },
        }));
    }
    assert!(shown(&all).is_empty());
    assert!(engine.waiting().is_empty());
    assert!(
        all.iter()
            .any(|c| matches!(c, Command::Request { released, .. }
        if released.iter().any(|r| matches!(r, Released::Refusal { .. }))))
    );
}

#[test]
fn without_an_operator_the_question_is_unanswered() {
    let (engine, _) = Engine::new();
    let mut engine = engine.without_operator();
    let opening = super::must(super::prompted(&mut engine), "judged");
    engine.step(pass(MAIN, Site::PromptSubmit, opening, None));
    let out = asked(&mut engine, &question(false, true));
    assert!(shown(&out).is_empty());
    let given = released(&mut engine, &out);
    assert_eq!(result_text(&given).0, "unanswered: no operator");
}

#[test]
fn an_interrupt_withdraws_the_question() {
    let mut engine = started();
    asked(&mut engine, &question(false, true));
    engine.step(Event::Interrupt { agent: MAIN });
    assert!(engine.waiting().is_empty());
    let late = engine.step(Event::OperatorChose {
        request: RequestId(1),
        choice: Choice::Picks(vec![1]),
    });
    assert!(late.is_empty(), "{late:?}");
}

#[test]
fn a_resume_asks_nothing_again() {
    let mut engine = started();
    asked(&mut engine, &question(false, true));
    let mut after = Vec::new();
    for event in replay::close(&engine) {
        after.extend(engine.step(event));
    }
    assert!(!after.iter().any(|c| matches!(c, Command::Ask { .. })));
    assert!(engine.waiting().is_empty());
}

/// The receipt of an answer says what it is: the operator's answer, whole,
/// with the request as its source, not a question's words.
#[test]
fn the_receipt_of_an_answer_is_complete_and_names_the_request() {
    let mut engine = started();
    asked(&mut engine, &question(false, true));
    let out = engine.step(Event::OperatorChose {
        request: RequestId(1),
        choice: Choice::Picks(vec![2]),
    });
    let given = released(&mut engine, &out);
    let receipt = given.iter().find_map(|item| match item {
        Released::Result { outcome, .. } => Some(outcome.receipt.clone()),
        _ => None,
    });
    assert_eq!(receipt.as_ref().map(|r| r.coverage), Some(Coverage::Whole));

    assert_eq!(
        receipt.and_then(|r| r.source).as_deref(),
        Some("operator:ask#1")
    );
}

#[test]
fn a_dismissed_question_is_not_called_complete() {
    let mut engine = started();
    asked(&mut engine, &question(false, true));
    let out = engine.step(Event::OperatorChose {
        request: RequestId(1),
        choice: Choice::Dismissed,
    });
    let given = released(&mut engine, &out);
    let receipt = given.iter().find_map(|item| match item {
        Released::Result { outcome, .. } => Some(outcome.receipt.clone()),
        _ => None,
    });
    assert_eq!(
        receipt.as_ref().map(|r| r.coverage),
        Some(Coverage::Unknown)
    );
    assert_eq!(
        receipt.and_then(|r| r.source).as_deref(),
        Some("operator:ask#1")
    );
}

#[test]
fn a_call_cannot_make_the_hosts_grant() {
    let mut engine = started();
    let grant = Question {
        options: vec![("Yes".into(), "a".into()), ("No".into(), "b".into())],
        grant: true,
        claim: false,
        ..question(false, false)
    };
    assert!(shown(&asked(&mut engine, &grant)).is_empty());
    assert!(engine.waiting().is_empty());
}
