//! End-to-end loopback HTTP, journal durability, resume byte-parity, and
//! wiring tests for refused-text withholding (#1598).
use super::{CALL, KEY, TEXT, TRUNCATED, loopback};
use crate::journal::{FileJournal, read as read_journal, withhold::TextWithheld as JournalLine};
use crate::provider::{
    Endpoint, OpenAi, Secret,
    withhold::{WithholdJournal, attach_journal, recover_withheld},
};
use std::sync::{Arc, Mutex};
use writfold_harness::{
    engine::Engine,
    event::{Event, Released},
    id::{AgentId, CallId},
    port::{Journal as _, Model, ModelStep, Past},
    replay,
    tool::{Coverage, Outcome, Receipt, Status},
};
use writfold_runtime::testdir::Dir;

#[derive(Default)]
struct WithholdSink {
    lines: Mutex<Vec<JournalLine>>,
}

impl WithholdJournal for WithholdSink {
    fn text_withheld(&self, line: &JournalLine) -> Result<(), String> {
        if let Ok(mut v) = self.lines.lock() {
            v.push(line.clone());
        }
        Ok(())
    }
}

fn status_reply(status: u16, body: &str) -> loopback::Reply {
    loopback::Reply {
        status,
        head: String::new(),
        body: body.as_bytes().to_vec(),
    }
}

fn text_outcome(text: &str, source: Option<&str>) -> Outcome {
    Outcome {
        status: Status::Ok,
        text: text.to_owned(),
        receipt: Receipt {
            record: Some("ledger:s-1#1".into()),
            source: source.map(str::to_owned),
            coverage: Coverage::Whole,
            lines: None,
        },
        did: Vec::new(),
        pictures: Vec::new(),
    }
}

fn adapter_at(base: String) -> Result<OpenAi, String> {
    Ok(OpenAi::new(
        Endpoint::new(base, Secret::new(KEY.to_owned())?),
        "gpt-6.3-astra".into(),
    ))
}

fn assert_refused_withholds_all_three(code: u16) -> Result<(), String> {
    let (base, seen) = loopback::serve(vec![
        loopback::ok(CALL),
        status_reply(code, r#"{"error":{"message":"payload rejected"}}"#),
        loopback::ok(TEXT),
    ]);
    let sink = Arc::new(WithholdSink::default());
    let mut adapter = adapter_at(base)?;
    attach_journal(&mut adapter, sink.clone());
    let s0 = adapter.next(
        AgentId::MAIN,
        &[Released::Prompt {
            text: "KEEP_PROMPT_1598".into(),
        }],
    );
    assert!(s0.iter().any(|s| matches!(s, ModelStep::Call { .. })));
    let (r_body, a_body, n_body) = (
        "BAD_RESULT_TEXT_1598",
        "BAD_ATTACH_TEXT_1598",
        "BAD_NOTE_TEXT_1598",
    );
    let s1 = adapter.next(
        AgentId::MAIN,
        &[
            Released::Result {
                call: CallId(1),
                outcome: text_outcome(r_body, Some("docs/big.txt@worktree")),
            },
            Released::Attached {
                path: "notes.txt".into(),
                call: CallId(2),
                outcome: text_outcome(a_body, Some("notes.txt@worktree")),
            },
            Released::Note {
                source: "steer".into(),
                text: n_body.into(),
            },
        ],
    );
    let notice = s1
        .iter()
        .find_map(|s| match s {
            ModelStep::TextWithheld(w) => Some(w),
            _ => None,
        })
        .ok_or_else(|| format!("expected TextWithheld for {code}: {s1:?}"))?;
    assert_eq!((notice.status, notice.resent), (code, true));
    assert!(notice.reason.contains("payload rejected"));
    assert_eq!(notice.calls, vec![CallId(1), CallId(2)]);
    assert_eq!(notice.items.len(), 3);
    assert_eq!(notice.items[1].label, "@notes.txt");
    assert_eq!(notice.items[2].label, "note (steer)");
    let logged = sink.lines.lock().map_err(|_| "lock".to_owned())?.clone();
    assert_eq!(logged.len(), 3);
    assert!(logged.iter().all(|l| {
        l.status == code
            && l.replacement.starts_with("[withheld:")
            && l.replacement.ends_with(" chars]")
    }));
    let s2 = adapter.next(AgentId::MAIN, &[]);
    assert!(s2.iter().any(|s| matches!(s, ModelStep::Done)));
    let reqs = seen.lock().map_err(|_| "lock".to_owned())?;
    assert!(reqs[1].contains(r_body) && reqs[1].contains(a_body) && reqs[1].contains(n_body));
    assert!(!reqs[2].contains(r_body) && !reqs[2].contains(a_body) && !reqs[2].contains(n_body));
    assert!(
        reqs[2].contains("[withheld:")
            && reqs[2].contains("KEEP_PROMPT_1598")
            && reqs[2].contains("function_call")
    );
    Ok(())
}

/// HTTP 400, 413, and 422 with unaccepted tool result, `@` attachment, and note:
/// fsyncs `text_withheld` before retry, retries once and succeeds, keeps prompts/calls.
#[test]
fn refused_400_413_422_withhold_unaccepted_result_attachment_and_note_and_retry_once()
-> Result<(), String> {
    for code in [400u16, 413, 422] {
        assert_refused_withholds_all_three(code)?;
    }
    Ok(())
}

/// Second refusal on the retry stops cleanly with `ModelStep::Failed` and never retries a second time.
#[test]
fn second_refusal_on_retry_ends_without_second_retry() -> Result<(), String> {
    let (base, seen) = loopback::serve(vec![
        status_reply(400, r#"{"error":{"message":"invalid model"}}"#),
        status_reply(400, r#"{"error":{"message":"invalid model"}}"#),
    ]);
    let mut adapter = adapter_at(base)?;
    let s1 = adapter.next(
        AgentId::MAIN,
        &[
            Released::Prompt { text: "go".into() },
            Released::Note {
                source: "steer".into(),
                text: "extra context".into(),
            },
        ],
    );
    assert!(matches!(
        s1.first(),
        Some(ModelStep::TextWithheld(w)) if w.resent
    ));
    let s2 = adapter.next(AgentId::MAIN, &[]);
    assert!(
        s2.iter().any(|s| matches!(s, ModelStep::Failed(_))),
        "second 400 must fail the turn: {s2:?}"
    );
    assert!(
        !s2.iter()
            .any(|s| matches!(s, ModelStep::TextWithheld(w) if w.resent)),
        "must not retry a second time: {s2:?}"
    );
    let reqs = seen.lock().map_err(|_| "lock".to_owned())?;
    assert_eq!(reqs.len(), 2);
    Ok(())
}

/// 401, 403, 415, 429, 500, cut stream, connection refused, and operator stop
/// withhold nothing and write no `text_withheld` journal line.
#[test]
fn non_refusal_faults_401_403_415_429_500_cut_connect_stop_withhold_nothing() -> Result<(), String>
{
    let (base, _) = loopback::serve(vec![
        status_reply(401, "unauthorized"),
        status_reply(403, "forbidden"),
        status_reply(415, "unsupported media type"),
        status_reply(429, "insufficient_quota"),
        status_reply(500, "internal server error"),
        status_reply(500, "internal server error"),
        status_reply(500, "internal server error"),
        loopback::ok(TRUNCATED),
    ]);
    let sink = Arc::new(WithholdSink::default());
    let mut adapter = adapter_at(base)?;
    attach_journal(&mut adapter, sink.clone());

    let payload = [
        Released::Prompt { text: "go".into() },
        Released::Note {
            source: "steer".into(),
            text: "KEEP_UNWITHHELD_1598".into(),
        },
    ];
    for i in 0..6 {
        let rel: &[Released] = if i == 0 { &payload } else { &[] };
        let steps = adapter.next(AgentId::MAIN, rel);
        assert!(
            steps.iter().any(|s| matches!(s, ModelStep::Failed(_))),
            "attempt {i}: {steps:?}"
        );
        assert!(
            !steps
                .iter()
                .any(|s| matches!(s, ModelStep::TextWithheld(_))),
            "attempt {i} must not withhold: {steps:?}"
        );
    }
    assert!(adapter.body(AgentId::MAIN).contains("KEEP_UNWITHHELD_1598"));
    assert!(sink.lines.lock().map_err(|_| "lock".to_owned())?.is_empty());

    // Connection refused (unsent): withholds nothing.
    let sink2 = Arc::new(WithholdSink::default());
    let mut dead = adapter_at("http://127.0.0.1:1".into())?;
    attach_journal(&mut dead, sink2.clone());
    let s_conn = dead.next(AgentId::MAIN, &payload);
    assert!(s_conn.iter().any(|s| matches!(s, ModelStep::Failed(_))));
    assert!(dead.body(AgentId::MAIN).contains("KEEP_UNWITHHELD_1598"));
    assert!(
        sink2
            .lines
            .lock()
            .map_err(|_| "lock".to_owned())?
            .is_empty()
    );

    // Operator stop (`withdraw`): withholds nothing.
    let sink3 = Arc::new(WithholdSink::default());
    let mut stopped = adapter_at("http://127.0.0.1:1".into())?;
    attach_journal(&mut stopped, sink3.clone());
    let _ = stopped.assemble(AgentId::MAIN, &payload);
    stopped.withdraw(AgentId::MAIN);
    assert!(stopped.body(AgentId::MAIN).contains("KEEP_UNWITHHELD_1598"));
    assert!(
        sink3
            .lines
            .lock()
            .map_err(|_| "lock".to_owned())?
            .is_empty()
    );
    Ok(())
}

/// Previously accepted results, attachments, notes, plus all calls and prompts,
/// are never withheld when a later unaccepted item triggers HTTP 400.
#[test]
fn previously_accepted_items_calls_and_prompts_are_never_withheld() -> Result<(), String> {
    let (base, seen) = loopback::serve(vec![
        loopback::ok(CALL),
        loopback::ok(CALL),
        status_reply(400, r#"{"error":{"message":"bad second result"}}"#),
        loopback::ok(TEXT),
    ]);
    let mut adapter = adapter_at(base)?;

    // Step 1: prompt + attachment + note -> 200 (accepted!) + tool call 1.
    let _ = adapter.next(
        AgentId::MAIN,
        &[
            Released::Prompt {
                text: "PROMPT_ONE".into(),
            },
            Released::Attached {
                path: "accepted.txt".into(),
                call: CallId(10),
                outcome: text_outcome("ACCEPTED_ATTACH_BODY", Some("accepted.txt@worktree")),
            },
            Released::Note {
                source: "steer".into(),
                text: "ACCEPTED_NOTE_BODY".into(),
            },
        ],
    );
    // Step 2: result 1 -> 200 (accepted!) + tool call 2.
    let _ = adapter.next(
        AgentId::MAIN,
        &[Released::Result {
            call: CallId(11),
            outcome: text_outcome("ACCEPTED_RESULT_ONE", Some("a.rs@worktree")),
        }],
    );
    // Step 3: unaccepted result 2 -> 400 -> ONLY result 2 is withheld!
    let s3 = adapter.next(
        AgentId::MAIN,
        &[Released::Result {
            call: CallId(12),
            outcome: text_outcome("UNACCEPTED_RESULT_TWO", Some("b.rs@worktree")),
        }],
    );
    let notice = s3
        .iter()
        .find_map(|s| match s {
            ModelStep::TextWithheld(w) => Some(w),
            _ => None,
        })
        .ok_or("expected TextWithheld")?;
    assert_eq!(notice.calls, vec![CallId(12)]);
    assert_eq!(notice.items.len(), 1);
    assert!(notice.resent);

    let s4 = adapter.next(AgentId::MAIN, &[]);
    assert!(s4.iter().any(|s| matches!(s, ModelStep::Done)));

    let reqs = seen.lock().map_err(|_| "lock".to_owned())?;
    let retry_req = &reqs[3];
    assert!(retry_req.contains("PROMPT_ONE"));
    assert!(retry_req.contains("ACCEPTED_ATTACH_BODY"));
    assert!(retry_req.contains("ACCEPTED_NOTE_BODY"));
    assert!(retry_req.contains("ACCEPTED_RESULT_ONE"));
    assert!(!retry_req.contains("UNACCEPTED_RESULT_TWO"));
    assert!(retry_req.contains("[withheld:"));
    Ok(())
}

/// Resume after withholding reconstructs and sends the exact same bytes as the live retry.
#[test]
fn resume_after_withholding_sends_exact_same_bytes_as_live_retry() -> Result<(), String> {
    let dir = Dir::new("withhold-resume").map_err(|e| e.to_string())?;
    let journal_path = dir.join("session.jsonl");
    let (mut file, _) = FileJournal::open(&journal_path).map_err(|e| e.to_string())?;

    let (base, seen) = loopback::serve(vec![
        status_reply(422, r#"{"error":{"message":"unprocessable"}}"#),
        loopback::ok(TEXT),
    ]);
    let mut live = adapter_at(base)?;
    attach_journal(&mut live, Arc::new(file.log()));

    let released = vec![
        Released::Prompt {
            text: "check file".into(),
        },
        Released::Attached {
            path: "odd.txt".into(),
            call: CallId(1),
            outcome: text_outcome("RAW_ORIGINAL_TEXT_1598", Some("odd.txt@worktree")),
        },
        Released::Note {
            source: "steer".into(),
            text: "RAW_NOTE_TEXT_1598".into(),
        },
    ];
    // Write the original events into the journal (originals stay untouched in journal!).
    file.applied(&Event::SessionStart)?;
    file.applied(&Event::Prompt {
        agent: AgentId::MAIN,
        text: "check file".into(),
    })?;
    file.given(AgentId::MAIN, &released)?;

    let s1 = live.next(AgentId::MAIN, &released);
    assert!(matches!(
        s1.first(),
        Some(ModelStep::TextWithheld(w)) if w.resent
    ));
    let live_retry_body = live.body(AgentId::MAIN);
    let _ = live.next(AgentId::MAIN, &[]);
    drop(file);

    // Journal kept the original text AND recorded durable `text_withheld` lines.
    let raw_journal = std::fs::read_to_string(&journal_path).map_err(|e| e.to_string())?;
    assert!(raw_journal.contains("RAW_ORIGINAL_TEXT_1598"));
    assert!(raw_journal.contains("\"text_withheld\""));

    let read = read_journal(&journal_path)?.ok_or("no journal")?;
    assert_eq!(read.text_withheld.len(), 2);

    // Fresh adapter replayed from the same released history + `recover_withheld`.
    let mut resumed = adapter_at("http://127.0.0.1:1".into())?;
    let (fresh, first) = Engine::new();
    let _ = replay::replay_in(fresh, first, Vec::new(), &mut resumed);
    resumed.recall(AgentId::MAIN, Past::Released(&released));
    recover_withheld(&mut resumed, &read.text_withheld);

    let resumed_body = resumed.body(AgentId::MAIN);
    assert_eq!(resumed_body, live_retry_body);
    let reqs = seen.lock().map_err(|_| "lock".to_owned())?;
    assert!(reqs[1].contains("[withheld:"));
    Ok(())
}

/// Wiring witness for `native::withhold::{classify_status, take, retry}` (#1598).
#[test]
fn wiring_classify_status_take_and_retry_govern_text_withholding() -> Result<(), String> {
    // 1. Accepted item stays while unaccepted item is withheld on 400 and retried once.
    let (base, _) = loopback::serve(vec![
        loopback::ok(TEXT),
        status_reply(400, r#"{"error":{"message":"bad payload"}}"#),
        loopback::ok(TEXT),
    ]);
    let mut adapter = adapter_at(base)?;
    let _ = adapter.next(
        AgentId::MAIN,
        &[
            Released::Prompt { text: "p1".into() },
            Released::Note {
                source: "steer".into(),
                text: "ACCEPTED_NOTE_WIRING".into(),
            },
        ],
    );
    let steps = adapter.next(
        AgentId::MAIN,
        &[Released::Note {
            source: "steer".into(),
            text: "NEW_NOTE_WIRING".into(),
        }],
    );
    let notice = steps
        .iter()
        .find_map(|s| match s {
            ModelStep::TextWithheld(w) => Some(w),
            _ => None,
        })
        .ok_or("400 must trigger TextWithheld via classify_status")?;
    assert!(notice.resent, "retry must return true on first refusal");
    assert_eq!(
        notice.items.len(),
        1,
        "take must leave accepted note alone and withhold only the new note"
    );
    let body = adapter.body(AgentId::MAIN);
    assert!(body.contains("ACCEPTED_NOTE_WIRING"));
    assert!(!body.contains("NEW_NOTE_WIRING"));
    Ok(())
}
