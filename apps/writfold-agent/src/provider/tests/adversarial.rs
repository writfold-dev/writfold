//! The provider adapter against a hostile or broken server, over the real
//! client and a loopback socket (#454): what is submitted is checked by a
//! decoder that shares nothing with the adapter, and a response that is
//! slow, silent, endless, huge or cut ends the turn without a call.
use super::loopback::{Odd, ok, serve, serve_odd};
use super::*;
use crate::provider::{Endpoint, Limits, OpenAi, Secret};
use serde_json::{Value, json};
use std::time::Duration;
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Event, Released, View},
    id::{AgentId, CallId},
    mock::{MemoryJournal, MockPolicy, MockTools},
    port::{Model, ModelStep},
    tool::{Coverage, Outcome, Receipt, Status},
};

const SENTINEL: &str = "SENTINEL-7f3a-not-for-the-wire";

fn short(base: String, limits: Limits) -> OpenAi {
    let key = Secret::new(KEY.into()).unwrap_or_else(|_| std::process::abort());
    let mut endpoint = Endpoint::new(base, key);
    endpoint.limits = limits;
    OpenAi::new(endpoint, "test-model".into())
}

fn prompt(text: &str) -> Vec<Released> {
    vec![Released::Prompt {
        text: text.into(),
        blocks: Vec::new(),
    }]
}

fn result(call: u64, text: &str) -> Released {
    Released::Result {
        call: CallId(call),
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
    }
}

/// Two reads in one response, their argument deltas interleaved.
fn two_calls() -> String {
    let frame = |kind: &str, body: Value| format!("event: {kind}\ndata: {body}\n\n");
    let delta = |item: &str, index: u32, text: &str| {
        frame(
            "response.function_call_arguments.delta",
            json!({"type": "response.function_call_arguments.delta", "item_id": item,
                   "output_index": index, "delta": text}),
        )
    };
    let added = |item: &str, index: u32, call: &str| {
        frame(
            "response.output_item.added",
            json!({"type": "response.output_item.added", "output_index": index,
                   "item": {"type": "function_call", "id": item, "call_id": call,
                            "name": "read", "arguments": ""}}),
        )
    };
    let done = |item: &str, index: u32, call: &str, args: &str| {
        frame(
            "response.output_item.done",
            json!({"type": "response.output_item.done", "output_index": index,
                   "item": {"type": "function_call", "id": item, "call_id": call,
                            "name": "read", "arguments": args}}),
        )
    };
    let (a, b) = (
        r#"{"path":"a.rs","range":"L1-L9"}"#,
        r#"{"path":"b.rs","range":"L1-L9"}"#,
    );
    let mut out = frame(
        "response.created",
        json!({"type": "response.created", "response": {"id": "r", "status": "in_progress"}}),
    );
    out += &added("fc_a", 0, "call_a");
    out += &added("fc_b", 1, "call_b");
    out += &delta("fc_a", 0, &a[..12]);
    out += &delta("fc_b", 1, &b[..12]);
    out += &delta("fc_a", 0, &a[12..]);
    out += &delta("fc_b", 1, &b[12..]);
    out += &done("fc_a", 0, "call_a", a);
    out += &done("fc_b", 1, "call_b", b);
    out += &frame(
        "response.completed",
        json!({"type": "response.completed", "response": {"id": "r", "status": "completed",
               "usage": {"total_tokens": 10}}}),
    );
    out
}

/// What a request's raw bytes say, read with serde_json alone: the body
/// as a value, and the `input` items as (type or role, id, text) rows.
fn decode(raw: &str) -> (Value, Vec<(String, String, String)>) {
    let body = raw.split_once("\r\n\r\n").map_or("", |(_, body)| body);
    let value: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let rows = value["input"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|item| {
                    let kind = item["type"]
                        .as_str()
                        .or(item["role"].as_str())
                        .unwrap_or("?");
                    let id = item["call_id"].as_str().unwrap_or("");
                    let text = ["content", "arguments", "output"]
                        .iter()
                        .find_map(|key| item[key].as_str())
                        .unwrap_or("");
                    (kind.to_owned(), id.to_owned(), text.to_owned())
                })
                .collect()
        })
        .unwrap_or_default();
    (value, rows)
}

/// The failures of one decoded request against what was written down
/// beforehand; empty when it is as expected.
fn problems(raw: &str, want: &[(&str, &str, &str)]) -> Vec<String> {
    let (value, rows) = decode(raw);
    let mut found = Vec::new();
    if value["store"] != json!(false) || value["stream"] != json!(true) {
        found.push("store and stream".to_owned());
    }
    if raw.contains(SENTINEL) || value.to_string().contains(KEY) {
        found.push("a secret reached the body".to_owned());
    }
    let got: Vec<(&str, &str, &str)> = rows
        .iter()
        .map(|(a, b, c)| (a.as_str(), b.as_str(), c.as_str()))
        .collect();
    if got != want {
        found.push(format!("input is {got:?}"));
    }
    found
}

fn drive_two_calls() -> (Vec<String>, String) {
    let (base, seen) = serve(vec![ok(&two_calls()), ok(TEXT)]);
    let mut adapter = short(base, Limits::default());
    let first = adapter.next(AgentId::MAIN, &prompt("look at both"));
    assert!(
        matches!(
            first.as_slice(),
            [
                ModelStep::Items { .. },
                ModelStep::Usage(writfold_harness::event::Used {
                    total: Some(10),
                    ..
                }),
                ModelStep::Call { .. },
                ModelStep::Call { .. }
            ]
        ),
        "{first:?}"
    );
    let rows = [result(1, "alpha says A"), result(2, "beta says B")];
    adapter.next(AgentId::MAIN, &rows);
    let sent = seen.lock().map(|l| l.clone()).unwrap_or_default();
    let second = sent.get(1).cloned().unwrap_or_default();
    (sent, second)
}

#[test]
fn what_is_submitted_matches_what_was_written_down_beforehand_and_the_checker_can_fail() {
    let (sent, second) = drive_two_calls();
    assert_eq!(sent.len(), 2, "two requests, no more");
    assert_eq!(
        problems(&sent[0], &[("user", "", "look at both")]),
        Vec::<String>::new()
    );
    let want = [
        ("user", "", "look at both"),
        (
            "function_call",
            "call_a",
            r#"{"path":"a.rs","range":"L1-L9"}"#,
        ),
        (
            "function_call",
            "call_b",
            r#"{"path":"b.rs","range":"L1-L9"}"#,
        ),
        (
            "function_call_output",
            "call_a",
            "alpha says A\n# coverage=complete",
        ),
        (
            "function_call_output",
            "call_b",
            "beta says B\n# coverage=complete",
        ),
    ];
    let loose: Vec<(&str, &str, &str)> = want
        .iter()
        .map(|(a, b, c)| (*a, *b, c.split('\n').next().unwrap_or("")))
        .collect();
    let (_, rows) = decode(&second);
    let kinds: Vec<(&str, &str)> = rows
        .iter()
        .map(|(a, b, _)| (a.as_str(), b.as_str()))
        .collect();
    assert_eq!(
        kinds,
        want.iter().map(|(a, b, _)| (*a, *b)).collect::<Vec<_>>()
    );
    for (row, want) in rows.iter().zip(&loose) {
        assert!(row.2.starts_with(want.2), "{row:?} against {want:?}");
    }
    // Plant a swapped result and a leaked sentinel after assembly: the
    // checker must say so, or it checks nothing.
    let swapped = second
        .replace("call_a\",\"output\"", "call_X\",\"output\"")
        .replace("call_b\",\"output\"", "call_a\",\"output\"")
        .replace("call_X", "call_b");
    let leaked = second.replacen("look at both", &format!("look at both {SENTINEL}"), 1);
    let want_loose = |raw: &str| {
        decode(raw)
            .1
            .iter()
            .map(|(a, b, c)| (a.clone(), b.clone(), c.clone()))
            .collect::<Vec<_>>()
    };
    assert_ne!(
        want_loose(&swapped),
        want_loose(&second),
        "the plant changed something"
    );
    assert!(
        decode(&swapped)
            .1
            .iter()
            .any(|(k, id, text)| k == "function_call_output"
                && id == "call_a"
                && text.starts_with("beta")),
        "a swapped result is visible to the second decoder"
    );
    assert!(problems(&leaked, &[]).iter().any(|p| p.contains("secret")));
}

#[test]
fn interleaved_argument_deltas_make_each_call_whole_in_the_order_written() {
    let (base, _) = serve(vec![ok(&two_calls())]);
    let steps = short(base, Limits::default()).next(AgentId::MAIN, &prompt("go"));
    let subjects: Vec<&str> = steps
        .iter()
        .filter_map(|step| match step {
            ModelStep::Call { subject, .. } => Some(subject.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(subjects, ["a.rs", "b.rs"]);
}

fn quick() -> Limits {
    Limits {
        idle: Duration::from_millis(300),
        total: Duration::from_secs(60),
        cap: 1 << 20,
    }
}

fn ended_without_a_call(steps: &[ModelStep]) -> bool {
    matches!(steps.last(), Some(ModelStep::Failed(_)))
        && steps.iter().all(|s| {
            !matches!(
                s,
                ModelStep::Call { .. } | ModelStep::Done | ModelStep::Usage(_)
            )
        })
}

#[test]
fn a_server_that_never_answers_ends_the_turn_and_is_not_taken_for_an_answer() {
    let base = serve_odd(Odd::Silent);
    let steps = short(base, quick()).next(AgentId::MAIN, &prompt("go"));
    assert!(ended_without_a_call(&steps), "{steps:?}");
}

#[test]
fn a_stream_that_goes_quiet_after_some_text_keeps_the_text_and_runs_no_call() {
    let partial: String = TEXT
        .split("event: response.completed")
        .next()
        .unwrap_or("")
        .to_owned();
    let base = serve_odd(Odd::Stall(partial));
    let steps = short(base, quick()).next(AgentId::MAIN, &prompt("go"));
    assert!(
        steps
            .iter()
            .all(|s| !matches!(s, ModelStep::Call { .. } | ModelStep::Done)),
        "{steps:?}"
    );
    assert!(
        matches!(steps.last(), Some(ModelStep::Failed(_))),
        "{steps:?}"
    );
}

#[test]
fn a_response_that_never_ends_is_cut_at_its_total_time_though_it_is_never_idle() {
    let base = serve_odd(Odd::Drip);
    let limits = Limits {
        idle: Duration::from_secs(60),
        total: Duration::from_millis(500),
        cap: 1 << 20,
    };
    let began = std::time::Instant::now();
    let steps = short(base, limits).next(AgentId::MAIN, &prompt("go"));
    assert!(began.elapsed() < Duration::from_secs(50));
    assert!(
        matches!(steps.last(), Some(ModelStep::Failed(why)) if why.contains("took too long")),
        "{steps:?}"
    );
}

#[test]
fn a_response_larger_than_the_cap_is_refused_whole() {
    let base = serve_odd(Odd::Huge(64 << 10));
    let limits = Limits {
        cap: 4096,
        ..Limits::default()
    };
    let steps = short(base, limits).next(AgentId::MAIN, &prompt("go"));
    assert!(
        matches!(steps.last(), Some(ModelStep::Failed(why)) if why.contains("too large")),
        "{steps:?}"
    );
    assert!(ended_without_a_call(&steps), "{steps:?}");
}

#[test]
fn a_stream_cut_short_is_an_uncertain_turn_never_a_settled_one() {
    let (base, _) = serve(vec![ok(TRUNCATED)]);
    let mut adapter = short(base, Limits::default());
    let (mut engine, _) = Engine::new();
    let tools = MockTools { tools: Vec::new() };
    let (mut policy, mut journal) = (MockPolicy::default(), MemoryJournal::default());
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut adapter,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    let views = driver.settle(&mut engine, &mut ports, 200);
    let said = format!("{views:?}");
    assert!(
        said.contains("RequestFailed { agent: AgentId(0), request: 1"),
        "{said}"
    );
    let ended: Vec<_> = views
        .iter()
        .filter_map(|v| match v {
            View::TurnEnded { how, .. } => Some(*how),
            _ => None,
        })
        .collect();
    assert!(
        !ended.is_empty() && ended.iter().all(|how| format!("{how:?}") == "Interrupted"),
        "{ended:?}"
    );
}
