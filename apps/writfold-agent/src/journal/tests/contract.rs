//! Unit tests for the journal contract (#1406), wall-clock times & single-stored
//! output (#920), and result class & question right (#1514).
use super::*;
use crate::journal::{
    external::{AppendOutcome, append_idempotent},
    stream::{StreamItem, StreamReader},
    time,
};
use serde_json::{Value, json};
use std::ops::ControlFlow;
use std::time::Duration;
use writfold_harness::{
    engine::Engine,
    event::{Answer, Command, Event, Used, View, Wanted},
    id::{AgentId, CallId, Consult, RequestId},
    mock::ScriptedModel,
    replay,
    site::{Site, Verdict},
    tool::{Coverage, Kind, Outcome, Receipt, ResultClass, Status},
};

#[test]
fn consecutive_seq_across_resume_and_gap_detection() -> TestResult {
    let (_dir, at) = scratch("seq-resume")?;
    let (mut journal, _) = opened(&at)?;
    journal.applied(&Event::SessionStart)?;
    journal.applied(&Event::Tick { now_ms: 1 })?;
    drop(journal);

    let (mut journal, prior) = opened(&at)?;
    let prior = prior.ok_or("expected prior read")?;
    assert_eq!(
        prior.contract,
        Some(crate::journal::contract::WRITE_CONTRACT)
    );
    assert_eq!(prior.last_seq, Some(2));
    assert!(prior.seq_gaps.is_empty());
    journal.applied(&Event::Resumed)?;
    journal.applied(&Event::Tick { now_ms: 2 })?;
    drop(journal);

    let after = read(&at)?.ok_or("no journal")?;
    assert_eq!(after.last_seq, Some(4));
    assert!(after.seq_gaps.is_empty());
    let seqs: Vec<Option<u64>> = after.stamps.iter().map(|s| s.seq).collect();
    assert_eq!(seqs, [Some(1), Some(2), Some(3), Some(4)]);

    // Inject a line jumping from seq 4 to seq 9 -> reader detects gap (5, 9).
    let mut text = std::fs::read_to_string(&at).map_err(|e| e.to_string())?;
    text.push_str(r#"{"applied":{"tick":3},"seq":9}"#);
    text.push('\n');
    std::fs::write(&at, text).map_err(|e| e.to_string())?;
    let gapped = read(&at)?.ok_or("no journal")?;
    assert_eq!(gapped.seq_gaps, [(5, 9)]);
    Ok(())
}

#[test]
fn skips_unknown_optional_lines_and_stops_on_must_understand() -> TestResult {
    let (_dir, at) = scratch("unknown-lines")?;
    let lines = [
        r#"{"applied":{"session_start":{"version":"0.7.0"}},"contract":1,"seq":1}"#,
        r#"{"future_metric":{"ms":42},"seq":2}"#,
        r#"{"applied":{"future_hint":{"note":"hi"}},"seq":3}"#,
        r#"{"applied":{"tick":7},"seq":4}"#,
    ];
    std::fs::write(&at, lines.join("\n") + "\n").map_err(|e| e.to_string())?;
    let got = read(&at)?.ok_or("no journal")?;
    assert_eq!(got.skipped_unknown, 2);
    assert_eq!(got.events, [Event::SessionStart, Event::Tick { now_ms: 7 }]);

    let mut reader = StreamReader::open(&at).map_err(|e| e.to_string())?;
    let items = reader.read_past().map_err(|e| e.to_string())?;
    assert_eq!(reader.skipped_unknown(), 2);
    assert_eq!(reader.contract(), Some(1));
    assert!(matches!(items.last(), Some(StreamItem::Live)));
    let skipped_kinds: Vec<&str> = items
        .iter()
        .filter_map(|item| match item {
            StreamItem::Skipped { kind, .. } => Some(kind.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(skipped_kinds, ["future_metric", "applied.future_hint"]);

    // Adding a must_understand line stops both view() and StreamReader naming contract 2.
    let mut text = std::fs::read_to_string(&at).map_err(|e| e.to_string())?;
    text.push_str(
        r#"{"future_required":{"x":1},"must_understand":true,"requires_contract":2,"seq":5}"#,
    );
    text.push('\n');
    std::fs::write(&at, text).map_err(|e| e.to_string())?;
    let refused = view(&at).err().ok_or("expected refusal")?;
    assert_eq!(
        refused,
        Refused::RequiresContract {
            line: 5,
            required: Some(2),
            kind: "future_required".to_owned(),
        }
    );
    assert!(refused.to_string().contains("contract 2"), "{refused}");
    let mut reader2 = StreamReader::open(&at).map_err(|e| e.to_string())?;
    assert_eq!(reader2.read_past().err(), Some(refused));
    Ok(())
}

#[test]
fn idempotent_external_appends_record_once_and_answer_already_recorded() -> TestResult {
    let (_dir, at) = scratch("idempotent")?;
    let (journal, _) = opened(&at)?;
    let log = journal.log();
    assert_eq!(
        log.append_external("ext-1", json!({"answer": "yes"}))?,
        AppendOutcome::Recorded
    );
    assert_eq!(
        log.append_external("ext-1", json!({"answer": "yes"}))?,
        AppendOutcome::AlreadyRecorded
    );
    assert_eq!(
        AppendOutcome::AlreadyRecorded.to_string(),
        "already recorded"
    );
    drop(log);
    drop(journal);

    // File-level idempotent append sees "ext-1" already recorded, records "ext-2" once.
    assert_eq!(
        append_idempotent(&at, "ext-1", json!({"answer": "again"}))?,
        AppendOutcome::AlreadyRecorded
    );
    assert_eq!(
        append_idempotent(&at, "ext-2", json!({"answer": "ok"}))?,
        AppendOutcome::Recorded
    );
    assert_eq!(
        append_idempotent(&at, "ext-2", json!({"answer": "ok"}))?,
        AppendOutcome::AlreadyRecorded
    );
    let raw = std::fs::read_to_string(&at).map_err(|e| e.to_string())?;
    assert_eq!(raw.lines().count(), 2, "{raw}");
    Ok(())
}

#[test]
fn stream_reader_yields_past_live_then_newly_appended_lines() -> TestResult {
    let (_dir, at) = scratch("stream-live")?;
    let (mut journal, _) = opened(&at)?;
    journal.applied(&Event::Tick { now_ms: 10 })?;
    let mut reader = StreamReader::open(&at).map_err(|e| e.to_string())?;
    let past = reader.read_past().map_err(|e| e.to_string())?;
    assert_eq!(past.len(), 2);
    assert!(matches!(
        &past[0],
        StreamItem::Line { line, .. }
            if matches!(line.as_ref(), Line::Applied(Event::Tick { now_ms: 10 }))
    ));
    assert_eq!(past[1], StreamItem::Live);

    journal.applied(&Event::Tick { now_ms: 20 })?;
    let mut seen_live = Vec::new();
    reader
        .follow(Duration::from_millis(5), |step| match step {
            Some(item) => {
                seen_live.push(item);
                ControlFlow::Break(())
            }
            None => ControlFlow::Break(()),
        })
        .map_err(|e| e.to_string())?;
    assert_eq!(seen_live.len(), 1);
    assert!(matches!(
        &seen_live[0],
        StreamItem::Line { line, .. }
            if matches!(line.as_ref(), Line::Applied(Event::Tick { now_ms: 20 }))
    ));
    Ok(())
}

fn sample_events() -> Vec<Event> {
    vec![
        Event::SessionStart,
        Event::Prompt {
            agent: AgentId::MAIN,
            text: "check".into(),
            blocks: Vec::new(),
        },
        Event::Verdict {
            agent: AgentId::MAIN,
            site: Site::PromptSubmit,
            consult: Consult(1),
            call: None,
            verdict: Verdict::pass(),
        },
        Event::ModelUsage {
            agent: AgentId::MAIN,
            used: Used {
                total: Some(150),
                input: Some(100),
                cached: Some(50),
                written: None,
                after: Some(1),
                output: Some(50),
            },
            stated: None,
        },
        Event::ModelCalls {
            agent: AgentId::MAIN,
            calls: vec![Wanted::recorded(
                writfold_harness::event::Named {
                    tool: "read".into(),
                    kind: Kind::Read,
                    subject: "a.rs".into(),
                    args: String::new(),
                },
                Default::default(),
            )],
        },
        Event::Verdict {
            agent: AgentId::MAIN,
            site: Site::PreTool,
            consult: Consult(2),
            call: Some(CallId(1)),
            verdict: Verdict::pass(),
        },
        Event::ToolReturned {
            call: CallId(1),
            outcome: Outcome {
                pictures: Vec::new(),
                status: Status::Ok,
                text: "1│hello\n".into(),
                receipt: Receipt {
                    record: None,
                    source: Some("a.rs@worktree#L1-L1".into()),
                    coverage: Coverage::Whole,
                    lines: None,
                },
                did: Vec::new(),
            },
        },
        Event::Verdict {
            agent: AgentId::MAIN,
            site: Site::PostTool,
            consult: Consult(3),
            call: Some(CallId(1)),
            verdict: Verdict::pass(),
        },
        Event::ModelText {
            agent: AgentId::MAIN,
            text: "done".into(),
        },
        Event::ModelDone {
            agent: AgentId::MAIN,
        },
    ]
}

#[test]
fn wall_clock_at_timestamps_never_affect_engine_replay() -> TestResult {
    let (_dir, at) = scratch("at-invariance")?;
    let (mut journal, _) = opened(&at)?;
    for ev in &sample_events() {
        journal.applied(ev)?;
    }
    drop(journal);

    let raw = std::fs::read_to_string(&at).map_err(|e| e.to_string())?;
    let mut stamped_count = 0usize;
    let mut rewritten = String::new();
    for (idx, line) in raw.lines().enumerate() {
        let mut val: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
        if val.get("at").and_then(Value::as_str).is_some() {
            stamped_count += 1;
            let shifted = time::format_utc(1_900_000_000 + u64::try_from(idx * 37).unwrap_or(0));
            val["at"] = json!(shifted);
        }
        rewritten.push_str(&val.to_string());
        rewritten.push('\n');
    }
    assert_eq!(stamped_count, 5, "{raw}");

    let (_dir2, at2) = scratch("at-shifted")?;
    std::fs::write(&at2, rewritten).map_err(|e| e.to_string())?;
    let read_a = read(&at)?.ok_or("no a")?;
    let read_b = read(&at2)?.ok_or("no b")?;
    assert_eq!(read_a.events, read_b.events);

    let replay_views = |evs: Vec<Event>| -> (u64, Vec<View>) {
        let (fresh, first) = Engine::new();
        let engine = fresh.with_digest(crate::digest::of);
        let mut model = ScriptedModel::default();
        let (engine, cmds) = replay::replay_in(engine, first, evs, &mut model);
        let views = cmds
            .into_iter()
            .filter_map(|c| match c {
                Command::Show(v) => Some(v),
                _ => None,
            })
            .collect();
        (engine.applied(), views)
    };
    assert_eq!(replay_views(read_a.events), replay_views(read_b.events));
    Ok(())
}

#[test]
fn single_stored_command_output_deduplicates_on_disk_and_reconstructs_on_read() -> TestResult {
    let (_dir, at) = scratch("single-output")?;
    let (mut journal, _) = opened(&at)?;
    let payload = "UNIQUE_SINGLE_STORED_OUTPUT_TOKEN_920\nSECOND_LINE_920\n";
    journal.applied(&Event::ToolOutput {
        call: CallId(7),
        chunk: "UNIQUE_SINGLE_STORED_OUTPUT_TOKEN_920\n".into(),
    })?;
    journal.applied(&Event::ToolOutput {
        call: CallId(7),
        chunk: "SECOND_LINE_920\n".into(),
    })?;
    let full_text = format!("{payload}\nexit 0\nchanged nothing on disk\n");
    journal.result_class(CallId(7), ResultClass::Ok);
    journal.applied(&Event::ToolReturned {
        call: CallId(7),
        outcome: Outcome {
            pictures: Vec::new(),
            status: Status::Ok,
            text: full_text.clone(),
            receipt: Receipt {
                record: None,
                source: None,
                coverage: Coverage::Unknown,
                lines: None,
            },
            did: vec![writfold_harness::did::Did::Exit(Some(0))],
        },
    })?;
    drop(journal);

    let raw = std::fs::read_to_string(&at).map_err(|e| e.to_string())?;
    assert_eq!(
        raw.matches("UNIQUE_SINGLE_STORED_OUTPUT_TOKEN_920").count(),
        1,
        "output bytes must be stored only once:\n{raw}"
    );
    assert!(raw.contains("\"chunks_digest\":\"sha256:"), "{raw}");
    assert!(raw.contains("\"text_digest\":\"sha256:"), "{raw}");
    assert!(raw.contains("\"class\":\"ok\""), "{raw}");

    let decoded = read(&at)?.ok_or("no journal")?;
    assert_eq!(decoded.classes.get(&CallId(7)), Some(&ResultClass::Ok));
    let returned = decoded.events.iter().find_map(|ev| match ev {
        Event::ToolReturned { call, outcome } if *call == CallId(7) => Some(outcome.text.as_str()),
        _ => None,
    });
    assert_eq!(returned, Some(full_text.as_str()));

    // Tampering with chunks_digest is rejected as damaged.
    let tampered = raw.replacen(
        "\"chunks_digest\":\"sha256:",
        "\"chunks_digest\":\"sha256:0000",
        1,
    );
    std::fs::write(&at, tampered).map_err(|e| e.to_string())?;
    assert!(matches!(view(&at), Err(Refused::Damaged(3, _))));
    Ok(())
}

#[test]
fn operator_refusal_records_asked_right_and_refused_operator_class() -> TestResult {
    let (_dir, at) = scratch("op-refusal")?;
    let (mut journal, _) = opened(&at)?;
    journal.applied(&Event::SessionStart)?;
    journal.asked(RequestId(1), AgentId::MAIN, CallId(11), "outside")?;
    journal.applied(&Event::OperatorAnswer {
        request: RequestId(1),
        answer: Answer::Refuse,
        words: 0,
        said: Some("not allowed".into()),
        folders: false,
        digest: "sha256:bb".into(),
    })?;
    journal.given(
        AgentId::MAIN,
        &[writfold_harness::event::Released::Refusal {
            call: CallId(11),
            reason: "operator refused: not allowed".into(),
            fix: None,
        }],
    )?;
    drop(journal);

    let got = read(&at)?.ok_or("no journal")?;
    assert_eq!(
        got.classes.get(&CallId(11)),
        Some(&ResultClass::RefusedOperator)
    );
    assert!(got.rows.iter().any(|row| matches!(
        row,
        Line::Asked { request, call, right, .. }
            if *request == RequestId(1) && *call == CallId(11) && right == "outside"
    )));
    Ok(())
}
