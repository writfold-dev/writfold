//! A way out (#456): a request no call waits on, raised by the host after a
//! refusal, answered by the operator, carried out by the host with the
//! chosen label and nothing else. It survives the end of the refused
//! agent's turn, one is open at a time, and a resume closes it.
use super::batch::started;
use crate::event::{Closure, Command, Event, View};
use crate::id::RequestId;
use crate::question::{Choice, Question};

fn way() -> Question {
    Question {
        text: "attempts do not reconcile: attempt a-1 of gate unit was begun and has no filing"
            .into(),
        options: vec![
            (
                "reconcile to a-1.json".into(),
                "close it as that filing".into(),
            ),
            ("abandon the attempt".into(), "record it as failed".into()),
            ("leave it open".into(), "changes stay refused".into()),
        ],
        many: false,
        typed: false,
        grant: false,
        claim: false,
    }
}

fn asked(commands: &[Command]) -> Vec<RequestId> {
    (commands.iter())
        .filter_map(|command| match command {
            Command::Ask { request, .. } => Some(*request),
            _ => None,
        })
        .collect()
}

fn settled(commands: &[Command]) -> Vec<String> {
    (commands.iter())
        .filter_map(|command| match command {
            Command::Settle { label, .. } => Some(label.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_operator_is_shown_the_request_and_the_label_chosen_is_carried_out() {
    let mut engine = started();
    let out = engine.step(Event::WayOut { question: way() });
    assert_eq!(asked(&out), [RequestId(1)]);
    assert!(out.iter().any(|c| matches!(
        c,
        Command::Show(View::Asked { question: Some(q), .. }) if *q == way()
    )));
    let out = engine.step(Event::OperatorChose {
        request: RequestId(1),
        choice: Choice::Picks(vec![2]),
    });
    assert_eq!(settled(&out), ["abandon the attempt"]);
    assert!(engine.waiting().is_empty());
}

#[test]
fn a_dismissal_and_an_unoffered_choice_carry_nothing_out() {
    let mut engine = started();
    engine.step(Event::WayOut { question: way() });
    let out = engine.step(Event::OperatorChose {
        request: RequestId(1),
        choice: Choice::Picks(vec![4]),
    });
    assert!(settled(&out).is_empty());
    assert_eq!(engine.waiting(), [RequestId(1)], "still open");
    let out = engine.step(Event::OperatorChose {
        request: RequestId(1),
        choice: Choice::Dismissed,
    });
    assert!(settled(&out).is_empty());
    assert!(engine.waiting().is_empty());
}

#[test]
fn one_is_open_at_a_time_and_a_resume_closes_it() {
    let mut engine = started();
    engine.step(Event::WayOut { question: way() });
    let again = engine.step(Event::WayOut { question: way() });
    assert!(asked(&again).is_empty(), "the same question twice");
    assert_eq!(engine.waiting().len(), 1);
    let out = engine.step(Event::Resumed);
    assert!(out.iter().any(|c| matches!(
        c,
        Command::Show(View::Closed {
            how: Closure::Resumed,
            ..
        })
    )));
    assert!(engine.waiting().is_empty());
}

#[test]
fn a_session_with_no_operator_raises_nothing() {
    let mut engine = started().without_operator();
    let out = engine.step(Event::WayOut { question: way() });
    assert!(asked(&out).is_empty());
    assert!(engine.waiting().is_empty());
}

#[test]
fn what_the_host_did_is_shown_as_a_notice() {
    let mut engine = started();
    let out = engine.step(Event::Settled {
        text: "attempt a-1 recorded as failed and closed; nothing was run".into(),
    });
    assert!(out.iter().any(|c| matches!(
        c,
        Command::Show(View::Notice { text, .. }) if text.contains("nothing was run")
    )));
}

fn grant(folder: &str) -> Question {
    Question {
        text: format!("Show {folder} to commands?"),
        options: vec![
            ("Yes".into(), "add it".into()),
            ("No".into(), "not now".into()),
        ],
        many: false,
        typed: false,
        grant: true,
        claim: false,
    }
}

#[test]
fn each_folder_is_asked_in_its_own_tab_and_its_answer_names_it() {
    let mut engine = started();
    let out = engine.step(Event::WayOut {
        question: grant("a"),
    });
    assert!(out.iter().any(|c| matches!(
        c,
        Command::Show(View::Asked { tool, .. }) if tool == "roots"
    )));
    engine.step(Event::WayOut {
        question: grant("a"),
    });
    engine.step(Event::WayOut {
        question: grant("b"),
    });
    engine.step(Event::WayOut { question: way() });
    assert_eq!(engine.waiting().len(), 3, "the same folder once");
    let out = engine.step(Event::OperatorChose {
        request: RequestId(2),
        choice: Choice::Picks(vec![1]),
    });
    assert!(out.iter().any(|c| matches!(
        c,
        Command::Settle { about, label } if about == "Show b to commands?" && label == "Yes"
    )));
}

#[test]
fn a_grant_travels_in_a_questions_arguments() {
    let q = grant("a");
    assert_eq!(Question::parse(&q.text, &q.encode()), Some(q.clone()));
    let plain = Question { grant: false, ..q };
    assert_eq!(Question::parse(&plain.text, &plain.encode()), Some(plain));
}
