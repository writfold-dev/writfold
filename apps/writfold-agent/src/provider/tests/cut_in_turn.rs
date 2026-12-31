//! Mid-turn context cut at the provider/history boundary (#1588):
//! second-mark calculation (`hard_at`), keeping the unsent tail across
//! oversized results + typed messages (`UnsentKept`), `[context cut inside a turn]`
//! marker, and end-to-end loopback + replay parity.
use super::loopback::{Reply, ok, serve};
use super::*;
use crate::provider::history::{History, Item, SUMMARY};
use crate::provider::{Endpoint, OpenAi, Secret, hard_at};
use serde_json::json;
use writfold_core::packet;
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Cut, Event, Released},
    id::{AgentId, CallId},
    mock::{Canned, MemoryJournal, MockPolicy, MockTools, Reply as Said},
    replay::replay_in,
    tool::{Coverage, Kind, Outcome, Receipt, Status},
};

fn big_outcome(chars: usize) -> Outcome {
    Outcome {
        pictures: Vec::new(),
        did: Vec::new(),
        status: Status::Ok,
        text: "b".repeat(chars),
        receipt: Receipt {
            record: None,
            source: Some("src/huge.rs".into()),
            coverage: Coverage::Whole,
            lines: None,
        },
    }
}

#[test]
fn hard_at_picks_lowest_mark_above_limit_and_zero_for_unknown_window() {
    let astra = crate::provider::DEFAULT_MODEL;
    assert_eq!(hard_at(250_000, astra), 272_000);
    assert_eq!(hard_at(500_000, astra), 945_000);
    assert_eq!(hard_at(1_000_000, astra), 1_000_000);
    assert_eq!(hard_at(0, astra), 0);
    assert_eq!(hard_at(120_000, "unlisted-model"), 0);
}

/// A result larger than the room, followed by a typed message, then a mid-turn
/// cut: both are in the request after it, and the summary was shown neither as
/// dropped. Planted miswire: keeping `packet::cut(&sizes, room)` alone drops
/// the oversized result.
#[test]
fn oversized_result_and_typed_message_stay_unsent_and_out_of_summary() {
    let agent = AgentId::MAIN;
    let mut history = History::default();
    history.release(
        agent,
        &[Released::Prompt {
            text: "earlier prompt".into(),
            blocks: Vec::new(),
        }],
    );
    for n in 0..3 {
        history.said(
            agent,
            "working",
            vec![(format!("old_{n}"), "read".into(), "{}".into())],
        );
        history.release(
            agent,
            &[Released::Result {
                call: CallId(n),
                outcome: big_outcome(1_000),
            }],
        );
    }
    // Latest response asks for a call whose result is larger than the 2,000-char room.
    history.said(
        agent,
        "reading huge file",
        vec![("huge_call".into(), "read".into(), "{}".into())],
    );
    history.release(
        agent,
        &[
            Released::Result {
                call: CallId(99),
                outcome: big_outcome(5_000),
            },
            Released::Prompt {
                text: "typed while working".into(),
                blocks: Vec::new(),
            },
        ],
    );
    let room = 2_000;
    // Planted miswire check: room count alone fits only the short typed prompt (1 item)
    // and would drop the 5,000-char unsent result!
    let sizes: Vec<usize> = history.items(agent).iter().rev().map(Item::size).collect();
    assert_eq!(
        packet::cut(&sizes, room),
        1,
        "planted miswire: room alone would drop the oversized unsent result"
    );

    let weight = history.weigh(agent, room).unwrap_or_default();
    assert!(weight.keep >= 2, "must keep both unsent items: {weight:?}");
    let dropped_wire: String = history
        .dropped(agent, weight.keep)
        .iter()
        .map(|i| i.wire().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!dropped_wire.contains("huge_call"), "call not dropped");
    assert!(
        !dropped_wire.contains(&"b".repeat(5_000)),
        "result not dropped"
    );
    assert!(
        !dropped_wire.contains("typed while working"),
        "typed message not dropped"
    );

    let cut = history.cut(agent, weight.keep, (0, 400_000), Some("sum"), true);
    assert!(matches!(cut, Cut::Done { .. }), "{cut:?}");
    let wire = json!(history.wire(agent)).to_string();
    assert!(wire.contains("[context cut inside a turn]"), "{wire}");
    assert!(wire.contains(SUMMARY), "{wire}");
    assert!(wire.contains("huge_call"), "{wire}");
    assert!(wire.contains(&"b".repeat(5_000)), "{wire}");
    assert!(wire.contains("typed while working"), "{wire}");
}

fn call_sse(input_tokens: u64) -> String {
    let row = |data: serde_json::Value| {
        let kind = data["type"].as_str().unwrap_or_default().to_owned();
        format!("event: {kind}\ndata: {data}\n\n")
    };
    let item = json!({"type": "function_call", "id": "fc_1", "call_id": "call_mid",
        "name": "read", "arguments": r#"{"path":"a"}"#});
    let mut body = row(json!({"type": "response.created",
        "response": {"id": "resp_1", "status": "in_progress"}}));
    body += &row(json!({"type": "response.output_item.added", "output_index": 0, "item": item}));
    body += &row(json!({"type": "response.output_item.done", "output_index": 0, "item": item}));
    body += &row(json!({"type": "response.completed",
        "response": {"id": "resp_1", "status": "completed",
        "usage": {"input_tokens": input_tokens, "output_tokens": 10,
                  "total_tokens": input_tokens + 10}}}));
    body
}

#[test]
fn loopback_mid_turn_cut_sends_marker_summary_and_replays_identically() {
    let replies: Vec<Reply> = [
        call_sse(100),
        call_sse(23_000),
        TEXT.to_owned(),
        TEXT.to_owned(),
    ]
    .iter()
    .map(|body| ok(body))
    .collect();
    let (base, seen) = serve(replies);
    let key = Secret::new(KEY.into()).unwrap_or_else(|_| std::process::abort());
    let mut live = OpenAi::new(Endpoint::new(base, key), "test-model".into());
    // Call #1: 100 + 22,500 < 25,000 (stays below limit so call #1 enters history).
    // Call #2: 23,000 + 22,500 = 45,500 >= hard (30,000): mid-turn cut drops
    // call #1 + result #1 (90,000 chars) while keeping call #2 + result #2 unsent!
    let mut engine = Engine::new().0.with_compact(25_000, 30_000);
    let (mut policy, mut journal) = (MockPolicy::default(), MemoryJournal::default());
    let tools = MockTools {
        tools: vec![Canned {
            name: "read",
            kind: Kind::Read,
            replies: vec![Said {
                subject: "",
                progress: &[],
                text: "x".repeat(90_000).leak(),
                source: "src/big.rs",
                coverage: Coverage::Whole,
            }],
        }],
    };
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "work through it".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut live,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    driver.settle(&mut engine, &mut ports, 1_000);
    let sent = seen.lock().map(|s| s.clone()).unwrap_or_default();
    assert!(
        sent.iter()
            .any(|raw| raw.contains("[context cut inside a turn]")),
        "mid-turn marker must appear in post-cut request: {} requests",
        sent.len()
    );
    assert!(
        sent.iter().any(|raw| raw.contains(SUMMARY)),
        "summary must appear in post-cut request"
    );
    let key2 = Secret::new(KEY.into()).unwrap_or_else(|_| std::process::abort());
    let mut resumed = OpenAi::new(
        Endpoint::new("http://127.0.0.1:1".into(), key2),
        "test-model".into(),
    );
    let (fresh, first) = Engine::new();
    let fresh = fresh.with_compact(25_000, 30_000);
    replay_in(fresh, first, journal.events.clone(), &mut resumed);
    assert_eq!(
        live.history.wire(AgentId::MAIN),
        resumed.history.wire(AgentId::MAIN)
    );
}
