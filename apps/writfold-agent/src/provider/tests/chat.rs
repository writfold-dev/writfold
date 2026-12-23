//! The Chat Completions wire (#1121) against a loopback server that plays
//! streams shaped as Kimi's and Z.ai's pages document them.
use super::loopback::{Reply, ok, serve};
use super::*;
use crate::provider::{Adapter, Endpoint, Heard, Secret, history::Item};
use crate::providers::{
    unoffered::{KIMI, ZAI},
    wire::{Chat, Wire},
};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Event, ModelChoice, Released, Used},
    id::{AgentId, CallId},
    mock::{Canned, MemoryJournal, MockPolicy, MockTools, Owed, Reply as Said},
    port::{Model, ModelStep},
    site::Site,
    tool::{Coverage, Kind, Outcome, Receipt, Status},
};

mod conversation;
mod limits;

const TEXT: &str = include_str!("../fixtures/chat/text.sse");
const CALL: &str = include_str!("../fixtures/chat/call.sse");
const CALLS: &str = include_str!("../fixtures/chat/calls.sse");
const MAIN: AgentId = AgentId::MAIN;

type Seen = Arc<Mutex<Vec<String>>>;

fn speaking(base: String, facts: &'static Chat) -> Adapter {
    let key = Secret::new(KEY.into()).unwrap_or_else(|_| std::process::abort());
    let model = if facts.asks_usage { "k3" } else { "glm-5.4" };
    let mut made = Adapter::new(Endpoint::new(base, key), model.into());
    made.speak(Wire::Chat(facts));
    made
}

fn on(replies: Vec<Reply>, facts: &'static Chat) -> (Adapter, Seen) {
    let (base, seen) = serve(replies);
    (speaking(base, facts), seen)
}

fn prompt(text: &str) -> Vec<Released> {
    vec![Released::Prompt { text: text.into() }]
}

fn bodies(seen: &Seen) -> Vec<Value> {
    let sent = seen.lock().map(|all| all.clone()).unwrap_or_default();
    (sent.iter())
        .filter_map(|one| serde_json::from_str(one.split("\r\n\r\n").nth(1)?).ok())
        .collect()
}

fn count(seen: &Seen) -> usize {
    seen.lock().map_or(0, |all| all.len())
}

/// A stream of chunks, each a `delta` and a finish reason.
fn stream(chunks: &[(Value, Option<&str>)]) -> String {
    let mut out = String::new();
    for (delta, finish) in chunks {
        let chunk = json!({"choices": [{"index": 0, "delta": delta, "finish_reason": finish}]});
        out.push_str(&format!("data: {chunk}\n\n"));
    }
    out + "data: [DONE]\n\n"
}

fn part(index: u64, id: &str, name: &str, arguments: &str) -> Value {
    json!({"tool_calls": [{"index": index, "id": id, "type": "function",
                           "function": {"name": name, "arguments": arguments}}]})
}

fn result(text: &str) -> Released {
    Released::Result {
        call: CallId(1),
        outcome: Outcome {
            status: Status::Ok,
            text: text.into(),
            receipt: Receipt {
                record: None,
                source: None,
                coverage: Coverage::Whole,
                lines: None,
            },
            did: Vec::new(),
        },
    }
}

fn read_of(path: &str, range: &str) -> ModelStep {
    ModelStep::Call {
        tool: "read".into(),
        kind: Kind::Read,
        subject: path.into(),
        args: range.into(),
    }
}

#[test]
fn a_text_answer_becomes_usage_text_and_done() {
    let (mut model, seen) = on(vec![ok(TEXT)], &KIMI);
    let used = Used {
        total: Some(150),
        input: Some(120),
        cached: Some(64),
        output: Some(30),
        ..Used::default()
    };
    assert_eq!(
        model.next(MAIN, &prompt("hi")),
        [
            ModelStep::Usage(used),
            ModelStep::Text("Café is open.".into()),
            ModelStep::Done
        ]
    );
    let sent = seen.lock().map(|all| all.concat()).unwrap_or_default();
    assert!(sent.starts_with("POST /chat/completions "));
    let agent = format!("user-agent: writfold/{}\r\n", env!("CARGO_PKG_VERSION"));
    assert!(sent.to_lowercase().contains(&agent));
}

#[test]
fn a_call_in_pieces_is_one_call_and_its_reasoning_goes_back_with_the_result() {
    let (mut model, seen) = on(vec![ok(CALL), ok(TEXT)], &KIMI);
    let steps = model.next(MAIN, &prompt("go"));
    assert_eq!(steps.len(), 4, "{steps:?}");
    assert!(matches!(&steps[0], ModelStep::Items { items, .. } if items.len() == 1));
    let used = Used {
        total: Some(240),
        input: Some(200),
        output: Some(40),
        ..Used::default()
    };
    assert_eq!(
        steps[1],
        ModelStep::Usage(used),
        "no cached count is reported"
    );
    assert_eq!(steps[2], ModelStep::Text("Reading it.".into()));
    assert_eq!(steps[3], read_of("src/config.rs", "L1-L9"));
    let steps = model.next(MAIN, &[result("limit = 3")]);
    assert_eq!(steps.last(), Some(&ModelStep::Done));
    let second = &bodies(&seen)[1]["messages"];
    let roles: Vec<&str> = (second.as_array().into_iter().flatten())
        .filter_map(|message| message["role"].as_str())
        .collect();
    assert_eq!(roles, ["system", "user", "assistant", "tool"]);
    assert_eq!(second[2]["reasoning_content"], "The file says the limit.");
    assert_eq!(second[2]["content"], "Reading it.");
    assert_eq!(second[2]["tool_calls"][0]["id"], "read:0");
    assert_eq!(second[3]["tool_call_id"], "read:0");
}

#[test]
fn several_calls_come_in_the_order_written_and_each_once() {
    let (mut model, _) = on(vec![ok(CALLS)], &ZAI);
    let steps = model.next(MAIN, &prompt("go"));
    let calls: Vec<&ModelStep> = (steps.iter())
        .filter(|step| matches!(step, ModelStep::Call { .. }))
        .collect();
    assert_eq!(calls, [&read_of("a.rs", ""), &read_of("b.rs", "")]);
}

#[test]
fn an_answer_that_is_not_whole_runs_no_call() {
    let read = || part(0, "one", "read", r#"{"path":"a.rs"}"#);
    let text = || (json!({"content": "So far"}), None);
    let ends = |reason: &'static str| (json!({}), Some(reason));
    let finished =
        |first: Value, reason: &'static str| stream(&[text(), (first, None), ends(reason)]);
    let two = |second: Value| stream(&[text(), (read(), None), (second, None), ends("tool_calls")]);
    let cut = |whole: &str| whole.split("data: [DONE]").next().unwrap_or("").to_owned();
    let error = "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"So far\"}}]}\n\ndata: {\"error\":{\"message\":\"the engine is overloaded\",\"type\":\"engine_overloaded_error\"}}\n\ndata: [DONE]\n\n";
    for (body, why) in [
        (
            cut(&stream(&[text(), (read(), None)])),
            "ended before the response completed",
        ),
        (finished(read(), "length"), "cut off (length)"),
        (finished(read(), "network_error"), "network_error"),
        (finished(read(), "sensitive"), "sensitive"),
        (finished(read(), "something_new"), "something_new"),
        (finished(json!({}), "tool_calls"), "made none"),
        (finished(read(), "stop"), "ended with `stop`"),
        (
            two(part(1, "one", "read", r#"{"path":"b.rs"}"#)),
            "with one ID",
        ),
        (
            two(part(1, "", "read", r#"{"path":"b.rs"}"#)),
            "without an ID",
        ),
        (
            two(part(1, "two", "", r#"{"path":"b.rs"}"#)),
            "without a name",
        ),
        (two(part(0, "two", "read", "{}")), "under one index"),
        (two(part(1, "two", "read", r#"{"path":"b.r"#)), "read"),
        (error.to_owned(), "the engine is overloaded"),
    ] {
        let (mut model, _) = on(vec![ok(&body)], &KIMI);
        let steps = model.next(MAIN, &prompt("go"));
        assert!(
            !(steps.iter()).any(|s| matches!(s, ModelStep::Call { .. } | ModelStep::Done)),
            "{why}: {steps:?}"
        );
        assert_eq!(
            steps.first(),
            Some(&ModelStep::Text("So far".into())),
            "{why}"
        );
        assert!(
            matches!(steps.last(), Some(ModelStep::Failed(said)) if said.contains(why)),
            "{why}: {steps:?}"
        );
    }
}

/// The counts come after the finish reason: a connection lost between the
/// two leaves a finished answer whose usage is not reported.
#[test]
fn a_finished_answer_cut_before_its_usage_is_finished() {
    let body = TEXT
        .split("data: {\"id\":\"chatcmpl-1\",\"object\":\"chat.completion.chunk\",\"choices\":[],");
    let body = body.into_iter().next().unwrap_or("").to_owned() + "data: {\"choi";
    let (mut model, _) = on(vec![ok(&body)], &KIMI);
    assert_eq!(
        model.next(MAIN, &prompt("hi")),
        [
            ModelStep::Usage(Used::default()),
            ModelStep::Text("Café is open.".into()),
            ModelStep::Done
        ]
    );
}

#[test]
fn an_empty_answer_is_done() {
    let body = stream(&[
        (json!({"role": "assistant"}), None),
        (json!({}), Some("stop")),
    ]);
    let (mut model, _) = on(vec![ok(&body)], &KIMI);
    assert_eq!(
        model.next(MAIN, &prompt("hi")),
        [ModelStep::Usage(Used::default()), ModelStep::Done]
    );
}

/// A chunk that cannot be read may have held anything: the answer keeps the
/// text before it and runs no call, even when the stream goes on to finish.
#[test]
fn a_garbled_chunk_fails_the_answer() {
    let start = stream(&[
        (json!({"content": "So far"}), None),
        (part(0, "one", "read", r#"{"path":"#), None),
    ])
    .replace("data: [DONE]\n\n", "");
    let end = stream(&[
        (part(0, "", "", r#""a.rs"}"#), None),
        (json!({}), Some("tool_calls")),
    ]);
    for garbled in ["{\"choices\":[{\"delta\":{\"con", "keep-alive", "42", ""] {
        let body = format!("{start}data: {garbled}\n\n{end}");
        let (mut model, _) = on(vec![ok(&body)], &KIMI);
        let steps = model.next(MAIN, &prompt("go"));
        assert_eq!(steps.len(), 2, "{garbled}: {steps:?}");
        assert_eq!(steps[0], ModelStep::Text("So far".into()));
        assert!(matches!(&steps[1], ModelStep::Failed(why) if why.contains("could not be read")));
    }
}
