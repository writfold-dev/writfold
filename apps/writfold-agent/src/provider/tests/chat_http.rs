//! Loopback HTTP error/fault mapping, withhold integration, tape replay, and
//! engine/policy parity over the Chat Completions wire (#1121).
use super::chat::{TestResult, chat_model, chat_text_sse, prompt, sse_chunk};
use super::loopback::{Reply, ok, serve};
use super::*;
use crate::provider::tape::Tape;
use serde_json::json;
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Event, Released, View},
    id::AgentId,
    mock::{Canned, MemoryJournal, MockPolicy, MockTools, Owed, Reply as Canned1},
    port::{Model, ModelStep},
    site::Site,
    tool::{Coverage, Kind},
};

#[test]
fn chat_error_mapping_401_429_and_400_withhold_and_retry() -> TestResult {
    let (base_401, seen_401) = serve(vec![
        Reply {
            status: 401,
            head: String::new(),
            body: br#"{"error":{"message":"invalid api key"}}"#.to_vec(),
        },
        ok(&chat_text_sse(&["unreachable"], None)),
    ]);
    let steps = chat_model(base_401, "k3.1-pro", true)?.next(AgentId::MAIN, &prompt("hi"));
    assert!(
        matches!(steps.last(), Some(ModelStep::Failed(w)) if w.contains("401") && w.contains("sign-in")),
        "{steps:?}"
    );
    assert_eq!(seen_401.lock().map_err(|e| e.to_string())?.len(), 1);

    let (base_429, seen_429) = serve(vec![
        Reply {
            status: 429,
            head: String::new(),
            body: br#"{"error":{"message":"5-hour limit reached, resets at 18:00 UTC"}}"#.to_vec(),
        },
        ok(&chat_text_sse(&["unreachable"], None)),
    ]);
    let steps = chat_model(base_429, "k3.1-pro", true)?.next(AgentId::MAIN, &prompt("hi"));
    assert!(
        matches!(steps.last(), Some(ModelStep::Failed(w)) if w.contains("5-hour limit reached")),
        "{steps:?}"
    );
    assert_eq!(seen_429.lock().map_err(|e| e.to_string())?.len(), 1);

    let (base_400, _) = serve(vec![Reply {
        status: 400,
        head: String::new(),
        body: br#"{"error":{"message":"invalid input payload"}}"#.to_vec(),
    }]);
    let mut m = chat_model(base_400, "k3.1-pro", true)?;
    m.stage(
        AgentId::MAIN,
        &[
            Released::Prompt {
                text: "check".into(),
                blocks: Vec::new(),
            },
            Released::Note {
                source: "extra".into(),
                text: "bad payload".into(),
            },
        ],
    );
    let steps = m.next(AgentId::MAIN, &[]);
    assert!(
        steps
            .iter()
            .any(|s| matches!(s, ModelStep::TextWithheld(w) if w.resent)),
        "expected native::withhold retry on 400: {steps:?}"
    );

    let (base_503, seen_503) = serve(vec![
        Reply {
            status: 503,
            head: "Retry-After: 0\r\n".to_owned(),
            body: b"{}".to_vec(),
        },
        ok(&chat_text_sse(&["recovered"], None)),
    ]);
    let steps = chat_model(base_503, "k3.1-pro", true)?.next(AgentId::MAIN, &prompt("hi"));
    assert!(
        steps
            .iter()
            .any(|s| matches!(s, ModelStep::Text(t) if t == "recovered"))
    );
    assert_eq!(seen_503.lock().map_err(|e| e.to_string())?.len(), 2);
    Ok(())
}

#[test]
fn chat_tape_record_and_replay_is_identical_without_key() -> TestResult {
    let tmp = crate::auth::tests::Tmp::new("chat-tape")?;
    let path = tmp.path().join("chat.jsonl");
    let sse = chat_text_sse(
        &["recorded ", "answer"],
        Some(json!({"prompt_tokens": 50, "completion_tokens": 10})),
    );
    let (base, _) = serve(vec![ok(&sse)]);
    let mut live = chat_model(base, "k3.1-pro", true)?;
    live.set_tape(Tape::record(&path)?);
    let first = live.next(AgentId::MAIN, &prompt("hello"));

    let saved = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    assert!(!saved.contains(KEY), "key leaked into tape");

    let mut replay = chat_model("http://127.0.0.1:1/v1".into(), "k3.1-pro", true)?;
    replay.set_tape(Tape::replay(&path)?);
    let second = replay.next(AgentId::MAIN, &prompt("hello"));
    assert_eq!(first, second);
    Ok(())
}

fn chat_call_sse(id: &str, name: &str, args: &str) -> String {
    let mut s = sse_chunk(&json!({
        "object": "chat.completion.chunk",
        "choices": [{"index": 0, "delta": {
            "tool_calls": [{"index": 0, "id": id, "type": "function",
                "function": {"name": name, "arguments": args}}]
        }, "finish_reason": "tool_calls"}]
    }));
    s.push_str("data: [DONE]\n\n");
    s
}

fn scripted_tools() -> MockTools {
    MockTools {
        tools: vec![
            Canned {
                name: "edit",
                kind: Kind::Write,
                replies: vec![Canned1 {
                    subject: "a.rs",
                    progress: &[],
                    text: "edited",
                    source: "a.rs@abc#L1-L1",
                    coverage: Coverage::Whole,
                }],
            },
            Canned {
                name: "read",
                kind: Kind::Read,
                replies: vec![Canned1 {
                    subject: "a.rs",
                    progress: &[],
                    text: "fn x() {}",
                    source: "a.rs@abc#L1-L1",
                    coverage: Coverage::Whole,
                }],
            },
        ],
    }
}

#[test]
fn scripted_policy_session_runs_unchanged_over_chat_wire() -> TestResult {
    let (base, seen) = serve(vec![
        ok(&chat_call_sse(
            "c1",
            "edit",
            r#"{"path":"a.rs","before":"x","after":"y"}"#,
        )),
        ok(&chat_call_sse("c2", "read", r#"{"path":"a.rs"}"#)),
        ok(&chat_text_sse(&["all checked"], None)),
    ]);
    let mut model = chat_model(base, "glm-5.4", false)?;
    let mut policy = MockPolicy {
        owed: vec![Owed {
            site: Site::PreTool,
            agent: None,
            kind: Some(Kind::Write),
            subject: "a.rs",
            until: "read a.rs",
            reason: "read before editing",
            fix: "read a.rs",
            rule: None,
        }],
        ..MockPolicy::default()
    };
    let tools = scripted_tools();
    let mut journal = MemoryJournal::default();
    let (mut engine, _) = Engine::new();
    let mut driver = Driver::default();
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "update a.rs".into(),
        blocks: Vec::new(),
    });
    let views = driver.settle(&mut engine, &mut ports, 200);
    let saw_refused = views.iter().any(
        |v| matches!(v, View::Refused { reason, .. } if reason.contains("read before editing")),
    );
    let saw_text = views
        .iter()
        .any(|v| matches!(v, View::Text { text, .. } if text == "all checked"));
    assert!(saw_refused, "expected policy refusal over chat wire");
    assert!(saw_text, "expected final text over chat wire");
    assert_eq!(seen.lock().map_err(|e| e.to_string())?.len(), 3);
    let (replayed, _) = writfold_harness::replay::replay(journal.events);
    assert_eq!(replayed.applied(), engine.applied());
    Ok(())
}
