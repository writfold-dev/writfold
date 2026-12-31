use super::*;
use crate::provider::{history::*, retry::*, sse::*, stream::*, tools};
use std::time::Duration;
use writfold_harness::{
    event::Released,
    id::{AgentId, CallId},
    tool::{Coverage, Kind, Outcome, Receipt, Status},
};

fn read(text: &str, split: usize) -> Result<Reply, Cut> {
    let (mut parser, mut reader) = (Sse::default(), Reader::default());
    for piece in text.as_bytes().chunks(split) {
        for frame in parser.feed(piece) {
            reader.frame(&frame);
        }
    }
    let cut = parser.unfinished().then(|| "cut".to_owned());
    reader.finish(cut)
}

#[test]
fn a_text_stream_reads_the_same_split_anywhere() {
    let whole = read(TEXT, TEXT.len());
    assert_eq!(whole.as_ref().map(|r| r.text.as_str()), Ok("Café is open."));
    assert_eq!(whole.as_ref().map(|r| r.used.total), Ok(Some(150)));
    // One byte at a time splits the two-byte letter and every line end.
    for split in [1, 2, 3, 7, 64] {
        assert_eq!(read(TEXT, split), whole, "split {split}");
    }
}

#[test]
fn crlf_comments_and_multiline_data_parse() {
    let mut parser = Sse::default();
    let frames = parser.feed(b": ping\r\nevent: x\r\ndata: a\r\ndata: b\r\n\r\ndata:c\n\n");
    let data: Vec<_> = frames.iter().map(|f| f.data.as_str()).collect();
    assert_eq!(data, ["a\nb", "c"]);
    assert!(!parser.unfinished());
}

#[test]
fn a_call_is_complete_only_at_its_item_and_carries_its_id() {
    let reply = read(CALL, 5).unwrap_or_default();
    assert_eq!(reply.text, "Reading it.");
    assert_eq!(reply.used.total, Some(240));
    assert_eq!(reply.calls.len(), 1);
    assert_eq!(reply.calls[0].id, "call_abc");
    assert_eq!(reply.calls[0].name, "read");
    assert_eq!(
        reply.calls[0].arguments,
        r#"{"path":"src/config.rs","range":"L1-L9"}"#
    );
}

#[test]
fn a_stream_that_ends_early_is_a_cut_never_a_reply() {
    let cut = read(TRUNCATED, 9).err().unwrap_or(Cut {
        text: String::new(),
        reason: String::new(),
    });
    assert_eq!(cut.reason, "cut");
    let failed = read(FAILED, 9).err();
    assert_eq!(failed.as_ref().map(|c| c.text.as_str()), Some("Starting"));
    assert!(failed.is_some_and(|c| c.reason.contains("internal error")));
    assert!(
        read(INCOMPLETE, 9)
            .err()
            .is_some_and(|c| c.reason.contains("max_output_tokens"))
    );
    assert!(
        read(UNFINISHED_CALL, 9)
            .err()
            .is_some_and(|c| c.reason.contains("never finished"))
    );
    // No terminal event and a clean end of the connection.
    assert!(read("", 4).is_err());
}

#[test]
fn only_the_five_tools_with_exactly_their_arguments_decode() {
    let ok = tools::decode("read", r#"{"path":"a.rs","range":"L1-L2"}"#);
    assert_eq!(
        ok.map(|d| (d.kind, d.subject, d.args)),
        Ok((Kind::Read, "a.rs".into(), "L1-L2".into()))
    );
    let edit = tools::decode("edit", r#"{"path":"a.rs","before":"x","after":"y"}"#);
    assert_eq!(
        edit.map(|d| d.args),
        Ok(r#"{"after":"y","before":"x"}"#.into())
    );
    let many = tools::decode(
        "edit",
        r#"{"path":"a.rs","edits":[{"before":"x","after":"y"},{"before":"p","after":"q"}]}"#,
    );
    assert_eq!(
        many.map(|d| d.args),
        Ok(r#"{"edits":[{"after":"y","before":"x"},{"after":"q","before":"p"}]}"#.into())
    );
    let create = tools::decode("edit", r#"{"path":"n.md","create":"hi\n"}"#);
    assert_eq!(create.map(|d| d.args), Ok(r#"{"create":"hi\n"}"#.into()));
    for bad in [
        r#"{"path":"a","create":"x","before":"b","after":"c"}"#,
        r#"{"path":"a","edits":[{"before":"x"}]}"#,
        r#"{"path":"a","edits":[{"before":"x","after":"y","more":1}]}"#,
        r#"{"path":"a","edits":"x"}"#,
        r#"{"path":"a"}"#,
        r#"{"path":"a","before":"x"}"#,
    ] {
        assert!(tools::decode("edit", bad).is_err(), "{bad}");
    }
    let found = tools::decode("search", r#"{"pattern":"TODO","regex":true,"limit":5}"#);
    assert_eq!(
        found.map(|d| (d.kind, d.subject, d.args)),
        Ok((
            Kind::Read,
            "TODO".into(),
            r#"{"limit":5,"regex":true}"#.into()
        ))
    );
    let listed = tools::decode("search", r#"{"paths":"src/*"}"#);
    assert_eq!(listed.map(|d| d.subject), Ok("--paths src/*".into()));
    for bad in [
        r#"{}"#,
        r#"{"pattern":"a","paths":"b"}"#,
        r#"{"pattern":"a","limit":"x"}"#,
        r#"{"pattern":"a","more":1}"#,
    ] {
        assert!(tools::decode("search", bad).is_err(), "{bad}");
    }
    assert!(tools::decode("run", r#"{"command":"ls","write":true}"#).is_ok());
    for bad in [
        ("teleport", "{}"),
        ("read", r#"{"path":"a","extra":1}"#),
        ("read", r#"{"path":3}"#),
        ("read", "[1]"),
        ("kb", r#"{"line":"find x""#),
    ] {
        assert!(tools::decode(bad.0, bad.1).is_err(), "{bad:?}");
    }
}

#[test]
fn retry_is_admitted_only_before_the_response_and_within_the_bound() {
    let busy = Failure::Status {
        code: 429,
        quota: false,
        wait: None,
    };
    assert_eq!(
        admit(1, Failure::Connect, false),
        Some(Duration::from_secs(2))
    );
    assert_eq!(admit(1, busy, false), Some(Duration::from_secs(2)));
    let asked = Failure::Status {
        code: 503,
        quota: false,
        wait: Some(900),
    };
    assert_eq!(
        admit(1, asked, false),
        Some(Duration::from_secs(MAX_WAIT_S))
    );
    // Never once a byte of the body arrived, never past the bound.
    assert_eq!(admit(1, busy, true), None);
    assert_eq!(admit(ATTEMPTS, busy, false), None);
    // Never where the provider may have started: unknown failures, 4xx, no quota.
    assert_eq!(admit(1, Failure::Other, false), None);
    for code in [400, 401, 403, 404, 408, 409, 422] {
        assert_eq!(
            admit(
                1,
                Failure::Status {
                    code,
                    quota: false,
                    wait: None
                },
                false
            ),
            None
        );
    }
    assert_eq!(
        admit(
            1,
            Failure::Status {
                code: 429,
                quota: true,
                wait: None
            },
            false
        ),
        None
    );
}

fn outcome() -> Outcome {
    Outcome {
        pictures: Vec::new(),
        did: Vec::new(),
        status: Status::Ok,
        text: "limit = 3\n".into(),
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Whole,
            lines: None,
        },
    }
}

#[test]
fn the_conversation_is_built_only_from_releases_and_replies() {
    let agent = AgentId::MAIN;
    let mut history = History::default();
    history.release(
        agent,
        &[Released::Prompt {
            text: "go".into(),
            blocks: Vec::new(),
        }],
    );
    history.said(
        agent,
        "ok",
        vec![("call_1".into(), "read".into(), "{}".into())],
    );
    history.release(
        agent,
        &[Released::Result {
            call: CallId(1),
            outcome: outcome(),
        }],
    );
    let wire: Vec<_> = history.items(agent).iter().map(Item::wire).collect();
    assert_eq!(wire[0]["content"], "go");
    assert_eq!(wire[2]["type"], "function_call");
    assert_eq!(wire[3]["call_id"], "call_1");
    assert!(
        wire[3]["output"]
            .as_str()
            .is_some_and(|o| o.starts_with("limit = 3\n# coverage=complete"))
    );
    // A late result, with nothing awaited, is context and not an output.
    history.release(
        agent,
        &[Released::Result {
            call: CallId(9),
            outcome: outcome(),
        }],
    );
    assert!(
        matches!(history.items(agent).last(), Some(Item::User { text, .. }) if text.starts_with("[late result]"))
    );
    // A new prompt closes a call the interrupted turn left unanswered.
    history.said(agent, "", vec![("call_2".into(), "kb".into(), "{}".into())]);
    history.release(
        agent,
        &[Released::Prompt {
            text: "again".into(),
            blocks: Vec::new(),
        }],
    );
    let items = history.items(agent);
    assert!(matches!(&items[items.len() - 2], Item::Output { id, .. } if id == "call_2"));
}

#[test]
fn an_ask_call_decodes_into_a_question_and_a_bad_one_is_refused_whole() {
    use writfold_harness::question::Question;
    let call = tools::decode(
        "ask",
        r#"{"question":"Which?","options":[{"label":"a","says":"first"},{"label":"b","says":"second"}],"many":true}"#,
    );
    let question = call
        .as_ref()
        .ok()
        .and_then(|call| Question::parse(&call.subject, &call.args));
    assert_eq!(call.map(|call| call.kind), Ok(Kind::Ask));
    assert_eq!(question.as_ref().map(|q| q.options.len()), Some(2));
    assert!(
        question.is_some_and(|q| q.many && q.typed),
        "typed is on by default"
    );
    for bad in [
        r#"{"question":"q"}"#,
        r#"{"question":"q","options":"a"}"#,
        r#"{"question":"q","options":[{"label":"a"}]}"#,
        r#"{"question":"q","options":[{"label":"a","says":"b","more":1}]}"#,
        r#"{"question":"q","options":[],"many":"yes"}"#,
        r#"{"question":"q","options":[],"extra":1}"#,
        r#"{"question":"q\u001f","options":[]}"#,
    ] {
        assert!(tools::decode("ask", bad).is_err(), "{bad}");
    }
    assert!(
        tools::definitions().iter().any(
            |tool| tool["name"] == "ask" && tool["parameters"]["additionalProperties"] == false
        )
    );
}

/// Two children of one profile send the same start, byte for byte, up to
/// their own task, and hold one copy of it (#532).
#[test]
fn children_of_one_profile_send_one_prefix_up_to_their_own_task() {
    let rows: writfold_harness::profile::Rows = vec![
        ("agent:reviewer".to_owned(), "Review only.".to_owned()),
        ("skill:verify".to_owned(), "Check each claim.".to_owned()),
    ]
    .into();
    let start = |agent: AgentId, task: &str| {
        let mut released: Vec<Released> = (0..rows.len())
            .map(|at| Released::Start {
                rows: rows.clone(),
                at,
            })
            .collect();
        released.push(Released::Prompt {
            text: task.to_owned(),
            blocks: Vec::new(),
        });
        (agent, released)
    };
    let mut history = History::default();
    for (agent, released) in [start(AgentId(1), "one"), start(AgentId(2), "two")] {
        history.release(agent, &released);
    }
    let wire = |agent| -> Vec<_> { history.items(agent).iter().map(Item::wire).collect() };
    let (one, two) = (wire(AgentId(1)), wire(AgentId(2)));
    assert_eq!(one[..2], two[..2]);
    assert_ne!(one[2], two[2]);
    assert_eq!(one[0]["content"], "[agent:reviewer] Review only.");
    let held = |agent| match history.items(agent).first() {
        Some(Item::Start(rows, _)) => Some(rows.clone()),
        _ => None,
    };
    assert!(matches!((held(AgentId(1)), held(AgentId(2))),
            (Some(a), Some(b)) if std::sync::Arc::ptr_eq(&a, &b)));
}
