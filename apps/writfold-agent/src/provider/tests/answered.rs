//! The request as sent holds one output for each call, whatever the engine
//! answered it with: the engine's side of the law is
//! `writfold-harness`, `engine/tests/answered.rs`.
use crate::provider::history::History;
use writfold_harness::{
    event::Released,
    id::{AgentId, CallId},
    tool::{Coverage, Outcome, Receipt, Status},
};

/// The `call_id` of each output in the request, and how many calls it holds.
fn outputs(history: &History) -> (Vec<String>, usize) {
    let wire = history.wire(AgentId::MAIN);
    let calls = (wire.iter())
        .filter(|item| item["type"] == "function_call")
        .count();
    let outputs = (wire.iter())
        .filter(|item| item["type"] == "function_call_output")
        .filter_map(|item| item["call_id"].as_str().map(str::to_owned))
        .collect();
    (outputs, calls)
}

fn called(history: &mut History, count: u64) -> Vec<String> {
    let ids: Vec<String> = (0..count).map(|n| format!("call_{n}")).collect();
    let calls = (ids.iter())
        .map(|id| (id.clone(), "read".into(), "{}".into()))
        .collect();
    history.said(AgentId::MAIN, "", calls);
    ids
}

#[test]
fn each_call_of_a_refused_step_has_its_output() {
    let mut history = History::default();
    let ids = called(&mut history, 9);
    let rows: Vec<Released> = (1..=9)
        .map(|n| Released::Refusal {
            call: CallId(n),
            reason: "the step asked for 9 calls".into(),
            fix: None,
        })
        .collect();
    history.release(AgentId::MAIN, &rows);
    assert_eq!(outputs(&history), (ids, 9));
}

/// A cut asked for between the stop and the next request closes the calls;
/// their rows arrive after it and add nothing.
#[test]
fn a_cut_before_the_stopped_calls_rows_answers_them_once() {
    let mut history = History::default();
    let ids = called(&mut history, 2);
    history.weigh(AgentId::MAIN, 1 << 20);
    history.release(
        AgentId::MAIN,
        &[1, 2].map(|n| Released::Interrupted { call: CallId(n) }),
    );
    assert_eq!(outputs(&history), (ids, 2));
    assert!(!format!("{:?}", history.wire(AgentId::MAIN)).contains("late result"));
}

/// A request held while words were judged is interrupted, its rows are put
/// back, and a cut comes before the next prompt: a result they hold still is
/// the call's one output, in place of the cut's "no result".
#[test]
fn a_result_that_arrives_after_a_cut_closed_its_call_takes_its_place() {
    let mut history = History::default();
    let ids = called(&mut history, 3);
    history.weigh(AgentId::MAIN, 1 << 20);
    let result = |n, text: &str| Released::Result {
        call: CallId(n),
        outcome: Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: Status::Ok,
            text: text.into(),
            receipt: Receipt {
                record: None,
                source: None,
                coverage: Coverage::Whole,
                lines: None,
            },
        },
    };
    history.release(
        AgentId::MAIN,
        &[
            result(1, "alpha-bytes"),
            Released::Interrupted { call: CallId(2) },
            Released::Refusal {
                call: CallId(3),
                reason: "gamma-refused".into(),
                fix: None,
            },
        ],
    );
    assert_eq!(outputs(&history), (ids, 3));
    let texts: Vec<String> = (history.wire(AgentId::MAIN).iter())
        .filter_map(|item| item["output"].as_str().map(str::to_owned))
        .collect();
    assert!(texts[0].starts_with("alpha-bytes"), "{texts:?}");
    assert!(texts[1].starts_with("no result"), "{texts:?}");
    assert!(texts[2].contains("gamma-refused"), "{texts:?}");
    assert!(!format!("{:?}", history.wire(AgentId::MAIN)).contains("late result"));
}
