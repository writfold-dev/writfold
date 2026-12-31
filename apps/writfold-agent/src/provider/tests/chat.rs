//! Chat Completions streaming wire tests (#1121):
//! SSE chunk parsing (text, single/parallel calls, split arguments, reasoning,
//! usage, cut streams, empty answers), deterministic request serialization,
//! and cross-provider reasoning suppression.
use super::loopback::{ok, serve};
use super::*;
use crate::provider::{
    Endpoint, OpenAi, Secret, live::Tap, sse::Sse, wire::chat::stream::Reader as ChatReader,
};
use crate::providers::Wire;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use writfold_harness::{
    event::{ModelChoice, Released, Used},
    id::{AgentId, CallId},
    port::{Model, ModelStep},
    tool::{Coverage, Outcome, Receipt, Status},
};

pub(super) type TestResult = Result<(), String>;

pub(super) fn key() -> Result<Secret, String> {
    Secret::new(KEY.into())
}

pub(super) fn chat_model(base: String, model: &str, keeps: bool) -> Result<OpenAi, String> {
    let held = crate::providers::key::Held::at(key()?, &[&base]);
    let endpoint = Endpoint::with_wire(base, held, Wire::Chat, keeps);
    Ok(OpenAi::new(endpoint, model.to_owned()))
}

pub(super) fn prompt(text: &str) -> Vec<Released> {
    vec![Released::Prompt {
        text: text.to_owned(),
        blocks: Vec::new(),
    }]
}

pub(super) fn sse_chunk(val: &Value) -> String {
    format!("data: {val}\n\n")
}

pub(super) fn chat_text_sse(parts: &[&str], usage: Option<Value>) -> String {
    let mut out = String::new();
    for part in parts {
        out.push_str(&sse_chunk(&json!({
            "id": "chatcmpl-1",
            "object": "chat.completion.chunk",
            "choices": [{"index": 0, "delta": {"content": part}, "finish_reason": null}]
        })));
    }
    out.push_str(&sse_chunk(&json!({
        "id": "chatcmpl-1",
        "object": "chat.completion.chunk",
        "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]
    })));
    if let Some(u) = usage {
        out.push_str(&sse_chunk(&json!({
            "id": "chatcmpl-1",
            "object": "chat.completion.chunk",
            "choices": [],
            "usage": u
        })));
    }
    out.push_str("data: [DONE]\n\n");
    out
}

fn read_chat(
    sse: &str,
    split: usize,
    keeps: bool,
) -> Result<crate::provider::stream::Reply, crate::provider::stream::Cut> {
    let mut parser = Sse::default();
    let mut reader = ChatReader::new(keeps);
    for piece in sse.as_bytes().chunks(split) {
        for frame in parser.feed(piece) {
            reader.frame(&frame);
        }
    }
    let cut = parser.unfinished().then(|| "cut".to_owned());
    reader.finish(cut)
}

#[test]
fn chat_text_stream_and_live_tap_match_across_arbitrary_splits() {
    let sse = chat_text_sse(
        &["Caf", "é is ", "open."],
        Some(json!({"prompt_tokens": 120, "completion_tokens": 30, "total_tokens": 150})),
    );
    let whole = read_chat(&sse, sse.len(), false);
    assert_eq!(whole.as_ref().map(|r| r.text.as_str()), Ok("Café is open."));
    assert_eq!(
        whole.as_ref().map(|r| r.used),
        Ok(Used {
            total: Some(150),
            input: Some(120),
            cached: None,
            written: None,
            output: Some(30),
            after: None,
        })
    );
    for split in [1, 2, 3, 7, 31] {
        assert_eq!(read_chat(&sse, split, false), whole, "split {split}");
        let painted = Arc::new(Mutex::new(String::new()));
        let sink = painted.clone();
        let mut tap = Tap::new(
            Some(Arc::new(move |_, words: &str| {
                if let Ok(mut buf) = sink.lock() {
                    buf.push_str(words);
                }
            })),
            AgentId::MAIN,
            Wire::Chat,
        );
        for piece in sse.as_bytes().chunks(split) {
            tap.bytes(piece);
        }
        let got = painted.lock().map(|b| b.clone()).unwrap_or_default();
        assert_eq!(got, "Café is open.", "tap split {split}");
    }
}

#[test]
fn chat_parallel_tool_calls_with_split_arguments_gather_by_index() {
    let mut sse = String::new();
    sse.push_str(&sse_chunk(&json!({
        "object": "chat.completion.chunk",
        "choices": [{"index": 0, "delta": {
            "tool_calls": [
                {"index": 0, "id": "call_a", "type": "function", "function": {"name": "read", "arguments": "{\"path\":"}},
                {"index": 1, "id": "call_b", "type": "function", "function": {"name": "search", "arguments": "{\"pattern\":"}}
            ]
        }, "finish_reason": null}]
    })));
    sse.push_str(&sse_chunk(&json!({
        "object": "chat.completion.chunk",
        "choices": [{"index": 0, "delta": {
            "tool_calls": [
                {"index": 1, "function": {"arguments": "\"TODO\"}"}},
                {"index": 0, "function": {"arguments": "\"src/lib.rs\"}"}}
            ]
        }, "finish_reason": null}]
    })));
    sse.push_str(&sse_chunk(&json!({
        "object": "chat.completion.chunk",
        "choices": [{"index": 0, "delta": {}, "finish_reason": "tool_calls"}]
    })));
    sse.push_str(&sse_chunk(&json!({
        "object": "chat.completion.chunk",
        "choices": [],
        "usage": {
            "prompt_tokens": 500,
            "completion_tokens": 45,
            "prompt_tokens_details": {"cached_tokens": 300}
        }
    })));
    sse.push_str("data: [DONE]\n\n");

    let reply = read_chat(&sse, 5, false).unwrap_or_default();
    assert_eq!(reply.calls.len(), 2);
    assert_eq!(reply.calls[0].id, "call_a");
    assert_eq!(reply.calls[0].name, "read");
    assert_eq!(reply.calls[0].arguments, r#"{"path":"src/lib.rs"}"#);
    assert_eq!(reply.calls[1].id, "call_b");
    assert_eq!(reply.calls[1].name, "search");
    assert_eq!(reply.calls[1].arguments, r#"{"pattern":"TODO"}"#);
    assert_eq!(reply.used.input, Some(500));
    assert_eq!(reply.used.cached, Some(300));
    assert_eq!(reply.used.output, Some(45));
    assert_eq!(reply.used.total, Some(545));
}

#[test]
fn chat_cut_stream_length_and_empty_answer_behave_correctly() {
    let partial = sse_chunk(&json!({
        "object": "chat.completion.chunk",
        "choices": [{"index": 0, "delta": {
            "content": "Starting",
            "tool_calls": [{"index": 0, "id": "call_1", "type": "function", "function": {"name": "read", "arguments": "{\"path\":"}}]
        }, "finish_reason": null}]
    }));
    let cut = read_chat(&partial, 7, false);
    assert_eq!(cut.err().map(|c| c.text), Some("Starting".to_owned()));

    let mut long_sse = sse_chunk(&json!({
        "object": "chat.completion.chunk",
        "choices": [{"index": 0, "delta": {"content": "Too long"}, "finish_reason": "length"}]
    }));
    long_sse.push_str("data: [DONE]\n\n");
    let err = read_chat(&long_sse, 16, false).err();
    assert!(err.is_some_and(|c| c.reason.contains("length") && c.text == "Too long"));

    assert!(read_chat("", 4, false).is_err());

    let empty_ok = chat_text_sse(&[], None);
    let reply = read_chat(&empty_ok, 8, false);
    assert!(
        reply
            .as_ref()
            .is_ok_and(|r| r.text.is_empty() && r.calls.is_empty())
    );
}

#[test]
fn chat_request_serialization_is_deterministic_and_encodes_efforts() -> TestResult {
    let make = |model: &str, effort: Option<&str>| -> Result<String, String> {
        let mut m = chat_model("http://127.0.0.1:1/v1".into(), model, true)?;
        m.effort = effort.map(str::to_owned);
        m.stage(AgentId::MAIN, &prompt("inspect src/lib.rs"));
        Ok(m.body(AgentId::MAIN))
    };
    let a = make("k3.1-pro", Some("medium"))?;
    let b = make("k3.1-pro", Some("medium"))?;
    assert_eq!(
        a, b,
        "same released events must produce byte-equal requests"
    );

    let parsed: Value = serde_json::from_str(&a).map_err(|e| e.to_string())?;
    assert_eq!(parsed["model"], "k3.1-pro");
    assert_eq!(parsed["stream"], true);
    assert_eq!(parsed["stream_options"]["include_usage"], true);
    assert_eq!(parsed["reasoning_effort"], "medium");
    assert_eq!(parsed["messages"][0]["role"], "system");
    assert_eq!(parsed["messages"][1]["role"], "user");
    assert_eq!(parsed["tools"][0]["type"], "function");
    assert!(parsed["tools"][0]["function"]["name"].is_string());

    let off: Value =
        serde_json::from_str(&make("glm-5.4", Some("none"))?).map_err(|e| e.to_string())?;
    assert_eq!(off["thinking"]["type"], "disabled");
    assert!(off.get("reasoning_effort").is_none());
    let on: Value =
        serde_json::from_str(&make("kimi-for-coding", Some("high"))?).map_err(|e| e.to_string())?;
    assert_eq!(on["thinking"]["type"], "enabled");
    Ok(())
}

fn call_with_reasoning(thought: &str) -> String {
    let mut s = sse_chunk(&json!({
        "object": "chat.completion.chunk",
        "choices": [{"index": 0, "delta": {"reasoning_content": thought}, "finish_reason": null}]
    }));
    s.push_str(&sse_chunk(&json!({
        "object": "chat.completion.chunk",
        "choices": [{"index": 0, "delta": {
            "tool_calls": [{"index": 0, "id": "call_1", "type": "function",
                "function": {"name": "read", "arguments": "{\"path\":\"a.rs\"}"}}]
        }, "finish_reason": "tool_calls"}]
    })));
    s.push_str("data: [DONE]\n\n");
    s
}

fn read_outcome() -> Vec<Released> {
    vec![Released::Result {
        call: CallId(1),
        outcome: Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: Status::Ok,
            text: "fn a() {}\n".into(),
            receipt: Receipt {
                record: None,
                source: None,
                coverage: Coverage::Whole,
                lines: None,
            },
        },
    }]
}

#[test]
fn chat_reasoning_sent_back_only_when_keeps_true_and_never_to_another_provider() -> TestResult {
    let (base_k, seen_k) = serve(vec![
        ok(&call_with_reasoning("kimi internal thought")),
        ok(&chat_text_sse(&["done"], None)),
    ]);
    let mut kimi = chat_model(base_k, "k3.1-pro", true)?;
    let steps = kimi.next(AgentId::MAIN, &prompt("check a.rs"));
    assert!(
        !steps
            .iter()
            .any(|s| matches!(s, ModelStep::Text(t) if t.contains("internal thought")))
    );
    kimi.next(AgentId::MAIN, &read_outcome());
    let reqs = seen_k.lock().map_err(|e| e.to_string())?.clone();
    assert!(reqs[0].starts_with("POST /chat/completions "));
    let second: Value = serde_json::from_str(reqs[1].split("\r\n\r\n").nth(1).unwrap_or(""))
        .map_err(|e| e.to_string())?;
    let msgs = second["messages"].as_array().ok_or("no messages")?;
    let asst = msgs
        .iter()
        .find(|m| m["role"] == "assistant")
        .ok_or("no assistant")?;
    assert_eq!(asst["reasoning_content"], "kimi internal thought");
    let tool_msg = msgs
        .iter()
        .find(|m| m["role"] == "tool")
        .ok_or("no tool msg")?;
    assert_eq!(tool_msg["tool_call_id"], "call_1");

    // Cross-provider switch NEVER sends the first provider's reasoning to the second!
    let (base_other, seen_other) = serve(vec![ok(&chat_text_sse(&["switched"], None))]);
    kimi.endpoint = Endpoint::with_wire(
        base_other.clone(),
        crate::providers::key::Held::at(key()?, &[&base_other]),
        Wire::Chat,
        true,
    );
    kimi.choose(
        AgentId::MAIN,
        &ModelChoice {
            id: "zai/glm-5.4".into(),
            effort: None,
        },
    );
    kimi.next(AgentId::MAIN, &prompt("continue"));
    let reqs_other = seen_other.lock().map_err(|e| e.to_string())?.clone();
    assert!(!reqs_other[0].contains("kimi internal thought"));
    Ok(())
}

#[test]
fn chat_keeps_false_never_sends_reasoning_back() -> TestResult {
    let (base_z, seen_z) = serve(vec![
        ok(&call_with_reasoning("zai hidden thought")),
        ok(&chat_text_sse(&["done"], None)),
    ]);
    let mut zai = chat_model(base_z, "glm-5.4", false)?;
    zai.next(AgentId::MAIN, &prompt("check a.rs"));
    zai.next(AgentId::MAIN, &read_outcome());
    let reqs_z = seen_z.lock().map_err(|e| e.to_string())?.clone();
    assert!(!reqs_z[1].contains("zai hidden thought"));
    Ok(())
}
