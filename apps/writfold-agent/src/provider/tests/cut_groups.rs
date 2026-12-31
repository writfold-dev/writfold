//! A response may make several calls (`parallel_tool_calls`), so their
//! results stand after all of them. A cut anywhere keeps each result with
//! its call: the provider refuses a request that holds one without the
//! other.
use super::loopback::{Reply, ok, serve};
use super::*;
use crate::provider::history::{History, Item};
use crate::provider::{Endpoint, OpenAi, Secret};
use serde_json::{Value, json};
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Cut, Event, Released},
    id::{AgentId, CallId},
    mock::{Canned, MemoryJournal, MockPolicy, MockTools, Reply as Said},
    replay::replay_in,
    tool::{Coverage, Kind, Outcome, Receipt, Status},
};

fn result(n: u64) -> Released {
    Released::Result {
        call: CallId(n),
        outcome: Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: Status::Ok,
            text: format!("bytes of {n}"),
            receipt: Receipt {
                record: None,
                source: None,
                coverage: Coverage::Whole,
                lines: None,
            },
        },
    }
}

fn prompt(text: &str) -> Released {
    Released::Prompt {
        text: text.into(),
        blocks: Vec::new(),
    }
}

/// One response of `n` calls, answered, with a note between two results.
fn step(history: &mut History, ids: &mut u64, n: u64) {
    let agent = AgentId::MAIN;
    let calls = (0..n)
        .map(|i| (format!("call_{}", *ids + i), "read".into(), "{}".into()))
        .collect();
    history.said(agent, "Reading.", calls);
    for i in 0..n {
        history.release(agent, &[result(*ids + i)]);
        if i == 0 {
            let (source, text) = ("harness".into(), "a note".into());
            history.release(agent, &[Released::Note { source, text }]);
        }
    }
    *ids += n;
}

fn talk(n: u64) -> History {
    let mut history = History::default();
    let mut ids = 0;
    history.release(AgentId::MAIN, &[prompt("first")]);
    step(&mut history, &mut ids, 1);
    step(&mut history, &mut ids, n);
    history.release(AgentId::MAIN, &[prompt("second")]);
    step(&mut history, &mut ids, n);
    history.said(AgentId::MAIN, "Done.", Vec::new());
    history
}

/// The calls and results of `ids` (kind, call ID), in order, that do not
/// pair: a result with no call before it, a call with no result after it.
pub(super) fn unpaired(rows: &[(bool, String)]) -> Vec<String> {
    let mut open: Vec<&str> = Vec::new();
    let mut bad = Vec::new();
    for (call, id) in rows {
        match call {
            true => open.push(id),
            false => match open.iter().position(|one| one == id) {
                Some(at) => {
                    open.remove(at);
                }
                None => bad.push(format!("output {id} without its call")),
            },
        }
    }
    bad.extend(
        open.iter()
            .map(|id| format!("call {id} without its output")),
    );
    bad
}

pub(super) fn wire_rows(input: &[Value]) -> Vec<(bool, String)> {
    (input.iter())
        .filter_map(|item| {
            let call = match item["type"].as_str()? {
                "function_call" => true,
                "function_call_output" => false,
                _ => return None,
            };
            Some((call, item["call_id"].as_str()?.to_owned()))
        })
        .collect()
}

fn item_rows(items: &[Item]) -> Vec<(bool, String)> {
    (items.iter())
        .filter_map(|item| match item {
            Item::Call { id, .. } => Some((true, id.clone())),
            Item::Output { id, .. } => Some((false, id.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn a_cut_at_every_position_parts_no_result_from_its_call() {
    let agent = AgentId::MAIN;
    let mut bad = Vec::new();
    for n in [2, 3, 8] {
        let len = talk(n).items(agent).len();
        for keep in 0..=len + 1 {
            let mut history = talk(n);
            let summed = unpaired(&item_rows(history.dropped(agent, keep)));
            let cut = history.cut(agent, keep, (0, 1_000_000), None, false);
            assert!(matches!(cut, Cut::Done { .. }), "{cut:?}");
            let sent = unpaired(&wire_rows(&history.wire(agent)));
            if !summed.is_empty() || !sent.is_empty() {
                bad.push(format!(
                    "{n} calls, keep {keep}: summary {summed:?}, sent {sent:?}"
                ));
            }
            // The newest `keep` items are still there.
            assert!(history.items(agent).len() >= keep.min(len), "{n} {keep}");
        }
    }
    assert!(
        bad.is_empty(),
        "{} cuts: {:#?}",
        bad.len(),
        &bad[..bad.len().min(6)]
    );
}

#[test]
fn the_cut_the_room_asks_for_parts_no_result_from_its_call() {
    let agent = AgentId::MAIN;
    for n in [2, 3, 8] {
        for room in 0..600 {
            let mut history = talk(n);
            let weight = history
                .weigh(agent, room)
                .unwrap_or_else(|| std::process::abort());
            let summed = item_rows(history.dropped(agent, weight.keep));
            assert_eq!(unpaired(&summed), Vec::<String>::new(), "{n} {room}");
            history.cut(agent, weight.keep, (0, 1_000_000), None, false);
            let sent = unpaired(&wire_rows(&history.wire(agent)));
            assert_eq!(sent, Vec::<String>::new(), "{n} {room}");
        }
    }
}

/// The latest place at or before `keep` newest that parts no group, found
/// the long way: no more is kept than must be.
#[test]
fn the_cut_moves_back_no_further_than_it_must() {
    let agent = AgentId::MAIN;
    for n in [2, 3, 8] {
        let before = talk(n).items(agent).to_vec();
        for keep in 0..=before.len() {
            let want = before.len() - keep;
            let at = (0..=want)
                .rev()
                .find(|at| unpaired(&item_rows(&before[..*at])).is_empty())
                .unwrap_or_default();
            assert_eq!(talk(n).dropped(agent, keep), &before[..at], "{n} {keep}");
        }
    }
}

#[test]
fn a_rewind_over_a_cut_group_leaves_every_call_with_its_result() {
    let agent = AgentId::MAIN;
    for n in [2, 3, 8] {
        let len = talk(n).items(agent).len();
        for keep in 0..=len {
            for passed in [0, 1] {
                let mut history = talk(n);
                history.cut(agent, keep, (0, 1_000_000), None, false);
                history.rewind(agent, passed);
                let sent = unpaired(&wire_rows(&history.wire(agent)));
                assert_eq!(sent, Vec::<String>::new(), "{n} {keep} {passed}");
            }
        }
    }
}

/// A response that makes `n` calls of `read`.
fn calls(n: u64) -> String {
    let row = |data: Value| {
        let kind = data["type"].as_str().unwrap_or_default().to_owned();
        format!("event: {kind}\ndata: {data}\n\n")
    };
    let mut body = row(json!({"type": "response.created",
        "response": {"id": "resp_n", "status": "in_progress"}}));
    for i in 0..n {
        let item = json!({"type": "function_call", "id": format!("fc_{i}"),
            "call_id": format!("call_p{i}"), "name": "read", "arguments": r#"{"path":"a"}"#});
        body += &row(json!({"type": "response.output_item.added",
            "output_index": i, "item": item}));
        body += &row(json!({"type": "response.output_item.done",
            "output_index": i, "item": item}));
    }
    body + &row(json!({"type": "response.completed",
        "response": {"id": "resp_n", "status": "completed",
        "usage": {"input_tokens": 9, "output_tokens": 9, "total_tokens": 18}}}))
}

fn tools(chars: usize) -> MockTools {
    MockTools {
        tools: vec![Canned {
            name: "read",
            kind: Kind::Read,
            replies: vec![Said {
                subject: "",
                progress: &[],
                text: "x".repeat(chars).leak(),
                source: "src/config.rs",
                coverage: Coverage::Whole,
            }],
        }],
    }
}

fn model(base: String) -> OpenAi {
    let key = Secret::new(KEY.into()).unwrap_or_else(|_| std::process::abort());
    OpenAi::new(Endpoint::new(base, key), "test-model".into())
}

/// The calls and results of the request in `raw` that do not pair.
fn parted(raw: &str) -> Vec<String> {
    let body = raw.split_once("\r\n\r\n").map_or(raw, |(_, body)| body);
    let body: Value = serde_json::from_str(body).unwrap_or_default();
    unpaired(&wire_rows(
        body["input"].as_array().map_or(&[], Vec::as_slice),
    ))
}

/// A turn of `n` calls, a `/compact` whose room falls inside their results,
/// a next prompt; then the same journal resumed, and rewound.
#[test]
fn a_session_compacted_inside_a_group_sends_whole_groups() {
    for n in [2, 3, 8] {
        // The room of this model holds 80,000 characters.
        for chars in [100, 15_000, 30_000, 50_000, 90_000] {
            let replies: Vec<Reply> = [&calls(n), TEXT, TEXT, TEXT, TEXT]
                .iter()
                .map(|body| ok(body))
                .collect();
            let (base, seen) = serve(replies);
            let mut live = model(base);
            let (mut engine, _) = Engine::new();
            let (mut policy, mut journal) = (MockPolicy::default(), MemoryJournal::default());
            let (tools, mut driver) = (tools(chars), Driver::default());
            let ask = |text: &str| Event::Prompt {
                agent: AgentId::MAIN,
                text: text.into(),
                blocks: Vec::new(),
            };
            for event in [ask("read"), Event::Compact { asked: None }, ask("go on")] {
                driver.push(event);
                let mut ports = Ports {
                    model: &mut live,
                    policy: &mut policy,
                    tools: &tools,
                    journal: Some(&mut journal),
                };
                driver.settle(&mut engine, &mut ports, 1_000);
            }
            let sent = seen.lock().map(|s| s.clone()).unwrap_or_default();
            // Results this long make a cut; where the newest items start
            // inside the group, the group is kept and nothing goes.
            let cuts = sent.iter().any(|raw| raw.contains("[context cut]"));
            assert_eq!(cuts, chars == 90_000, "{n} {chars}: {}", sent.len());
            for (at, raw) in sent.iter().enumerate() {
                assert_eq!(parted(raw), Vec::<String>::new(), "{n} {chars} #{at}");
            }
            let mut resumed = model("http://127.0.0.1:1".into());
            let (engine, first) = Engine::new();
            replay_in(engine, first, journal.events.clone(), &mut resumed);
            let both = [&live, &resumed].map(|model| model.history.wire(AgentId::MAIN));
            assert_eq!(both[0].len(), both[1].len(), "{n} {chars}");
            assert_eq!(unpaired(&wire_rows(&both[1])), Vec::<String>::new());
            resumed.history.rewind(AgentId::MAIN, 1);
            let left = resumed.history.wire(AgentId::MAIN);
            assert_eq!(unpaired(&wire_rows(&left)), Vec::<String>::new());
        }
    }
}

/// A journal that 0.6.0-dev.91.4 wrote: eight calls in one response, then a
/// `/compact` that kept the newest four items, so the last four results and
/// not their calls (the read texts are shortened). The journal holds how
/// many items were asked for, not which, so the cut is made again on
/// resume, and whole.
#[test]
fn a_session_an_older_release_cut_inside_a_group_resumes_whole() {
    let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/provider/fixtures/cut_mid_group_91_4.jsonl");
    let read = crate::journal::read(&at).ok().flatten();
    let events = read.map(|read| read.events).unwrap_or_default();
    let cut = events
        .iter()
        .any(|event| format!("{event:?}").contains("keep: 4"));
    assert!(cut, "the journal holds the old cut");
    let mut resumed = model("http://127.0.0.1:1".into());
    let (engine, first) = Engine::new();
    replay_in(engine, first, events, &mut resumed);
    let wire = resumed.history.wire(AgentId::MAIN);
    let rows = wire_rows(&wire);
    assert_eq!(unpaired(&rows), Vec::<String>::new());
    assert_eq!(rows.len(), 16, "the group is kept whole");
    let text = json!(wire).to_string();
    assert!(text.contains("[context cut]"), "{text}");
}
