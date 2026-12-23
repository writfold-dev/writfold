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

fn refused(status: u16, head: &str, body: &str) -> Reply {
    Reply {
        status,
        head: head.to_owned(),
        body: body.as_bytes().to_vec(),
    }
}

/// A 429 is asked again only when its provider documents it as passing, and
/// every other one is final with the provider's words.
#[test]
fn only_a_documented_passing_limit_is_asked_again() {
    let kimi =
        |kind: &str, said: &str| json!({"error": {"type": kind, "message": said}}).to_string();
    let zai =
        |code: &str, said: &str| json!({"error": {"code": code, "message": said}}).to_string();
    let cases: [(&'static Chat, u16, String, usize); 7] = [
        (
            &KIMI,
            429,
            kimi(
                "rate_limit_reached_error",
                "Organization-level concurrency limit reached",
            ),
            2,
        ),
        (
            &KIMI,
            429,
            kimi(
                "rate_limit_reached_error",
                "Organization-level TPD limit reached",
            ),
            1,
        ),
        (
            &KIMI,
            429,
            kimi(
                "exceeded_current_quota_error",
                "Token quota is insufficient",
            ),
            1,
        ),
        (&KIMI, 429, kimi("a_new_error", "Something else"), 1),
        (&ZAI, 429, zai("1302", "Rate limit reached for requests"), 2),
        (&ZAI, 429, zai("1308", "Usage limit reached for 5 hour"), 1),
        (
            &KIMI,
            401,
            kimi("invalid_authentication_error", "Invalid Authentication"),
            1,
        ),
    ];
    for (facts, status, body, requests) in cases {
        let first = refused(status, "Retry-After: 0\r\n", &body);
        let (mut model, seen) = on(vec![first, ok(TEXT)], facts);
        let steps = model.next(MAIN, &prompt("hi"));
        assert_eq!(count(&seen), requests, "{body}");
        if requests == 2 {
            assert_eq!(steps.last(), Some(&ModelStep::Done), "{body}");
        } else {
            let said = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let said = said["error"]["message"].as_str().unwrap_or("?").to_owned();
            assert!(
                matches!(steps.last(), Some(ModelStep::Failed(why))
                    if why.contains(&said) && why.contains(&status.to_string())),
                "{steps:?}"
            );
        }
    }
}

#[test]
fn an_interrupt_ends_the_wait_to_ask_again() {
    let body = json!({"error": {"code": "1305", "message": "overloaded"}}).to_string();
    let first = refused(429, "Retry-After: 30\r\n", &body);
    let (mut model, seen) = on(vec![first, ok(TEXT)], &ZAI);
    let cancels = model.canceller();
    let stop = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        cancels.stop(MAIN, &[MAIN]);
    });
    let begun = std::time::Instant::now();
    let steps = model.next(MAIN, &prompt("hi"));
    let _ = stop.join();
    assert!(begun.elapsed() < std::time::Duration::from_secs(20));
    assert!(matches!(steps.last(), Some(ModelStep::Failed(why)) if why == "interrupted"));
    assert_eq!(count(&seen), 1);
}

#[test]
fn a_request_says_what_its_providers_row_says_and_no_more() {
    let (mut kimi, seen) = on(vec![ok(TEXT)], &KIMI);
    kimi.effort = Some("high".into());
    kimi.brief("the project's rules");
    kimi.next(MAIN, &prompt("hi"));
    let sent = bodies(&seen).remove(0);
    assert_eq!(sent["model"], "k3");
    assert_eq!(sent["reasoning_effort"], "high");
    assert_eq!(sent["stream_options"], json!({"include_usage": true}));
    assert!(sent.get("tool_stream").is_none() && sent.get("thinking").is_none());
    assert_eq!(sent["messages"][1]["content"], "the project's rules");
    let first = &sent["tools"][0];
    assert_eq!(first["type"], "function");
    assert_eq!(first["function"]["name"], "read");
    assert!(first["function"]["parameters"]["properties"]["path"].is_object());

    let (mut zai, seen) = on(vec![ok(TEXT)], &ZAI);
    zai.next(MAIN, &prompt("hi"));
    let sent = bodies(&seen).remove(0);
    assert_eq!(sent["tool_stream"], true);
    assert_eq!(
        sent["thinking"],
        json!({"type": "enabled", "clear_thinking": false})
    );
    assert!(sent.get("stream_options").is_none() && sent.get("reasoning_effort").is_none());
}

#[test]
fn an_effort_the_model_does_not_take_sends_nothing() {
    let (mut model, seen) = on(vec![ok(TEXT)], &KIMI);
    model.effort = Some("medium".into());
    let steps = model.next(MAIN, &prompt("hi"));
    assert!(matches!(steps.last(), Some(ModelStep::Failed(why))
        if why == "k3 does not take effort `medium`; it takes low, high, max"));
    model.choose(
        MAIN,
        &ModelChoice {
            id: "kimi-for-coding-highspeed".into(),
            effort: Some("high".into()),
        },
    );
    let steps = model.next(MAIN, &[]);
    assert!(matches!(steps.last(), Some(ModelStep::Failed(why))
        if why.contains("takes no effort setting")));
    assert_eq!(count(&seen), 0);
}

/// Reasoning is kept for the address, model and account that wrote it.
#[test]
fn reasoning_is_not_sent_to_another_model() {
    let (mut model, seen) = on(vec![ok(CALL), ok(TEXT)], &KIMI);
    model.next(MAIN, &prompt("go"));
    model.choose(
        MAIN,
        &ModelChoice {
            id: "k3.1-pro".into(),
            effort: None,
        },
    );
    let steps = model.next(MAIN, &[result("limit = 3")]);
    assert!(
        matches!(steps.first(), Some(ModelStep::Dropped(_))),
        "{steps:?}"
    );
    let second = &bodies(&seen)[1];
    assert!(!second.to_string().contains("The file says the limit."));
    assert_eq!(second["messages"][2]["tool_calls"][0]["id"], "read:0");
}

/// Whatever was released, in whatever order: the calls of an assistant
/// message are answered directly after it, one `tool` message each, in the
/// calls' order, and every other row is there once and in its order. The
/// same releases give the same bytes.
#[test]
fn each_call_is_answered_next_to_its_message_in_order() {
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut pick = move |of: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % of
    };
    for _ in 0..500 {
        let mut script = Vec::new();
        let (mut made, mut rows) = (0, 0);
        for _ in 0..pick(6) + 1 {
            let calls: Vec<u64> = (0..pick(4)).map(|n| made + n).collect();
            made += calls.len() as u64;
            let mut released = Vec::new();
            let mut owed = calls.len();
            while owed > 0 || pick(3) == 0 {
                if owed > 0 && pick(2) == 0 {
                    released.push(result("done"));
                    owed -= 1;
                } else {
                    rows += 1;
                    released.push(Released::Note {
                        source: "n".into(),
                        text: rows.to_string(),
                    });
                }
            }
            script.push((pick(2) == 0, calls, released));
        }
        let build = || {
            let mut model = speaking("http://127.0.0.1:1".into(), &KIMI);
            model.history.release(MAIN, &prompt("go"));
            for (says, calls, released) in &script {
                let calls = (calls.iter())
                    .map(|n| (format!("c{n}"), "read".into(), "{}".into()))
                    .collect();
                model
                    .history
                    .said(MAIN, if *says { "ok" } else { "" }, calls);
                model.history.release(MAIN, released);
            }
            model.body(MAIN).unwrap_or_default()
        };
        let body = build();
        assert_eq!(body, build());
        let sent: Value = serde_json::from_str(&body).unwrap_or_default();
        let mut due = std::collections::VecDeque::new();
        let (mut answered, mut notes) = (0, Vec::new());
        for message in sent["messages"].as_array().into_iter().flatten() {
            match message["role"].as_str() {
                Some("tool") => {
                    assert_eq!(message["tool_call_id"].as_str(), due.pop_front().as_deref());
                    answered += 1;
                }
                role => {
                    assert!(
                        due.is_empty(),
                        "{role:?} between a call and its result: {body}"
                    );
                    due.extend(
                        (message["tool_calls"].as_array().into_iter().flatten())
                            .filter_map(|call| call["id"].as_str().map(str::to_owned)),
                    );
                    let note = message["content"]
                        .as_str()
                        .and_then(|c| c.strip_prefix("[n] "));
                    notes.extend(note.and_then(|n| n.parse::<u64>().ok()));
                }
            }
        }
        assert!(due.is_empty());
        assert_eq!(answered, made);
        assert_eq!(notes, (1..=rows).collect::<Vec<u64>>());
    }
}

#[test]
fn a_summary_is_asked_for_with_no_tools() {
    let (mut model, seen) = on(vec![ok(TEXT)], &ZAI);
    model.history.release(MAIN, &prompt("go"));
    model.history.said(MAIN, "one", Vec::new());
    model.history.release(MAIN, &prompt("again"));
    assert!(matches!(
        model.history.items(MAIN).first(),
        Some(Item::Prompt(_))
    ));
    let bytes = model.digest_request(MAIN, 1, "").unwrap_or_default();
    let digest = model.digest(MAIN, &bytes);
    assert_eq!(digest.text.as_deref(), Ok("Café is open."));
    let sent = bodies(&seen).remove(0);
    assert!(sent.get("tools").is_none());
    assert_eq!(sent["messages"][0]["role"], "system");
    assert_eq!(sent["reasoning_effort"], "low");
}

/// What the engine decides does not depend on the wire: a session with a
/// stop rule that is never met, over each form, leaves the same events but
/// for the kept items and the counts, and asks the policy the same things.
#[test]
fn a_session_under_policy_runs_the_same_over_both_wires() {
    let run = |mut model: Adapter| {
        let tools = MockTools {
            tools: vec![Canned {
                name: "read",
                kind: Kind::Read,
                replies: vec![Said {
                    subject: "config",
                    progress: &[],
                    text: "limit = 3",
                    source: "src/config.rs@abc#L1-L9",
                    coverage: Coverage::Whole,
                }],
            }],
        };
        let mut policy = MockPolicy::default();
        policy.owed.push(Owed {
            site: Site::Stop,
            agent: None,
            kind: None,
            subject: "",
            until: "never done",
            reason: "a gate is owed",
            fix: "run the gate",
            rule: None,
        });
        let (mut engine, _) = Engine::new();
        let (mut journal, mut driver) = (MemoryJournal::default(), Driver::default());
        driver.push(Event::Prompt {
            agent: MAIN,
            text: "check the limit".into(),
        });
        let mut ports = Ports {
            model: &mut model,
            policy: &mut policy,
            tools: &tools,
            journal: Some(&mut journal),
        };
        driver.settle(&mut engine, &mut ports, 200);
        let kept: Vec<Event> = (journal.events.into_iter())
            .filter(|event| !matches!(event, Event::ModelItems { .. } | Event::ModelUsage { .. }))
            .collect();
        (kept, policy.asked)
    };
    let responses = {
        let (base, _) = serve(vec![ok(super::CALL), ok(super::TEXT), ok(super::TEXT)]);
        let key = Secret::new(KEY.into()).unwrap_or_else(|_| std::process::abort());
        run(Adapter::new(Endpoint::new(base, key), "test-model".into()))
    };
    let chat = run(on(vec![ok(CALL), ok(TEXT), ok(TEXT)], &KIMI).0);
    assert!(chat.0.len() > 4);
    assert_eq!(chat, responses);
}

/// The wait before a request is sent again is said, and its end.
#[test]
fn the_wait_to_ask_again_is_said() {
    let body = json!({"error": {"code": "1302", "message": "Rate limit reached"}}).to_string();
    let first = refused(429, "Retry-After: 1\r\n", &body);
    let (mut model, _) = on(vec![first, ok(TEXT)], &ZAI);
    let waits = Arc::new(Mutex::new(Vec::new()));
    let log = waits.clone();
    model.set_live(Arc::new(move |_, heard| {
        if let (Heard::Resting(seconds), Ok(mut all)) = (heard, log.lock()) {
            all.push(seconds);
        }
    }));
    let steps = model.next(MAIN, &prompt("hi"));
    assert_eq!(steps.last(), Some(&ModelStep::Done));
    assert_eq!(
        waits.lock().map(|all| all.clone()).unwrap_or_default(),
        [1, 0]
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

#[test]
fn no_request_is_built_with_an_effort_the_model_does_not_take() {
    let (mut model, _) = on(Vec::new(), &KIMI);
    model.effort = Some("medium".into());
    model.history.release(MAIN, &prompt("go"));
    assert!(model.body(MAIN).is_err_and(|why| why.contains("`medium`")));
}
