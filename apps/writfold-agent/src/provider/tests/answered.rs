//! The request as sent holds one output for each call, whatever the engine
//! answered it with: the engine's side of the law is
//! `writfold-harness`, `engine/tests/answered.rs`.
use crate::provider::history::History;
use writfold_harness::{
    event::Released,
    id::{AgentId, CallId},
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
