//! The version on a start and a resume (#1587), and what the model was given.
use super::*;
use writfold_harness::event::{Event, Released};
use writfold_harness::id::{AgentId, CallId};

#[test]
fn earlier_journals_keep_each_childs_result_and_only_words_it_actually_said() -> TestResult {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/old-journals");
    for version in 1..=4 {
        for end in ["cut", "whole"] {
            let name = format!("v91.7.{version}-{end}.jsonl");
            let raw = std::fs::read_to_string(fixtures.join(&name)).map_err(|e| e.to_string())?;
            let lines = raw
                .lines()
                .map(decode::line)
                .collect::<Result<Vec<_>, _>>()?;
            for (id, child, got, other) in [
                (1, "alpha", "three apples", "two pears"),
                (2, "beta", "two pears", "three apples"),
            ] {
                let text = transcript::of(&lines, AgentId(id)).ok_or("missing transcript")?;
                assert!(text.contains(&format!("task-{child}:")), "{name}: {text}");
                assert!(text.contains(&format!("1│{got}")), "{name}: {text}");
                assert!(!text.contains(other), "{name}: {text}");
                let said = format!("said: {child} found {got}.");
                assert_eq!(text.contains(&said), end == "whole", "{name}: {text}");
            }
        }
    }
    Ok(())
}

#[test]
fn a_tick_beside_a_command_records_exactly_the_unasked_sites() -> TestResult {
    let event = Event::TickBeside {
        now_ms: 23,
        unasked: vec![Consult(8), Consult(13)],
    };
    let mut line = codec::applied(&event);
    assert_eq!(decode::line(&line.to_string())?, Line::Applied(event));
    line["applied"]["tick_beside"]["unasked"][1] = serde_json::json!("13");
    assert!(decode::line(&line.to_string()).is_err());
    Ok(())
}

#[test]
fn a_configure_line_identifies_its_address_rule() -> TestResult {
    let Event::Configure(current) = configured() else {
        return Err("no configuration".into());
    };
    let mut line = setup::encode(&current);
    assert!(!setup::decode(&line)?.former_addresses);
    let map = line.as_object_mut().ok_or("not an object")?;
    map.remove("plain_addresses");
    assert!(setup::decode(&line)?.former_addresses);
    line["plain_addresses"] = serde_json::json!("yes");
    assert!(setup::decode(&line).is_err());
    Ok(())
}

/// What ends an approval, and what reads it again as a call starts.
pub(super) fn approvals() -> [Event; 3] {
    let starting = Event::Starting {
        agent: AgentId(1),
        call: CallId(4),
    };
    let renewed = Event::OwedRenewed {
        agent: AgentId(1),
        met: vec![true, false],
    };
    [Event::Revoke { approval: 1 }, starting, renewed]
}

pub(super) fn partial_outcome() -> Outcome {
    Outcome {
        pictures: Vec::new(),
        did: Vec::new(),
        status: Status::Ok,
        text: "fn main() {}\n".into(),
        receipt: Receipt {
            record: Some("ledger:read src/main.rs".into()),
            source: Some("src/main.rs@4f2a91c#L1-L1".into()),
            coverage: Coverage::Partial { left: 3 },
            lines: Some(Lines {
                first: 1,
                returned: 1,
                total: 4,
            }),
        },
    }
}

/// This build's lines for `events`, the version written as `version`.
fn written(events: &[Event], version: &str) -> String {
    let own = format!("\"{}\"", env!("CARGO_PKG_VERSION"));
    let other = format!("\"{version}\"");
    (events.iter())
        .map(|event| codec::applied(event).to_string().replace(&own, &other) + "\n")
        .collect()
}

#[test]
fn a_start_and_a_resume_say_their_builds_and_the_engine_reads_neither() -> Result<(), String> {
    let events = [Event::SessionStart, Event::Resumed];
    let lines = |first, then| written(&events[..1], first) + &written(&events[1..], then);
    let read = |text: String| judged(text.as_bytes(), false).map_err(|why| why.to_string());
    let (one, _) = read(lines("1.0.0", "2.0.0"))?;
    let (other, _) = read(lines("2.0.0", "1.0.0"))?;
    assert_eq!(one.events, events);
    assert_eq!(other.events, events);
    assert_eq!(stamp::said(&one.builds), ["1.0.0", "2.0.0"]);
    assert_eq!(stamp::said(&other.builds), ["2.0.0", "1.0.0"]);
    // A release says its commit too.
    let line = r#"{"applied":{"session_start":{"version":"3","commit":"0123456789abcdef"}}}"#;
    let (released, _) = read(format!("{line}\n"))?;
    assert_eq!(stamp::said(&released.builds), ["3 (012345678)"]);
    // A journal from before this.
    let (old, _) = read(
        "{\"applied\":{\"session_start\":true}}\n{\"applied\":{\"resumed\":true}}\n".to_owned(),
    )?;
    assert_eq!(old.events, events);
    assert_eq!(stamp::said(&old.builds), [stamp::NOT_RECORDED]);
    Ok(())
}

#[test]
fn an_unread_marker_must_be_boolean_and_when_set_needs_a_reason() -> TestResult {
    use serde_json::json;
    let mut call = json!({"tool":"spawn", "kind":"spawn", "subject":"child", "args":"go"});
    let read = |call: &serde_json::Value| {
        let line = json!({"applied":{"calls":{"agent":0, "calls":[call]}}});
        decode::line(&line.to_string())
    };
    let single = |call: &serde_json::Value| {
        let mut one = call.clone();
        one["agent"] = json!(0);
        decode::line(&json!({"applied":{"call":one}}).to_string())
    };
    assert!(read(&call).is_ok() && single(&call).is_ok());
    call["unread"] = json!(false);
    assert!(read(&call).is_ok() && single(&call).is_ok());
    for marker in [json!(null), json!("true"), json!(1), json!(true)] {
        call["unread"] = marker;
        assert!(read(&call).is_err(), "{call}");
        assert!(single(&call).is_err(), "{call}");
    }
    call["unread"] = json!(true);
    call["wants"] = json!({"must":[], "would":[]});
    assert!(read(&call).is_err());
    call["wants"] = json!({"unread":"  "});
    assert!(read(&call).is_err());
    call["wants"] = json!({"unread":"spawn: missing task"});
    let Line::Applied(event) = read(&call)? else {
        return Err("the call was not read back".into());
    };
    assert_eq!(codec::applied(&event)["applied"]["calls"]["calls"][0], call);
    Ok(())
}

#[test]
fn what_was_given_is_written_once() -> Result<(), String> {
    let (_dir, at) = scratch("given")?;
    let (mut journal, _) = opened(&at)?;
    let outcome = partial_outcome();
    let result = |call| Released::Result {
        call: CallId(call),
        outcome: outcome.clone(),
    };
    let returned = Event::ToolReturned {
        call: CallId(1),
        outcome: outcome.clone(),
    };
    journal.applied(&returned)?;
    let refusal = Released::Refusal {
        call: CallId(3),
        reason: "not here".to_owned(),
        fix: None,
    };
    let prompt = Released::Prompt {
        text: "go".to_owned(),
        blocks: Vec::new(),
    };
    // Call 1 has its `returned` line; call 2 came from the harness alone.
    journal.given(AgentId(4), &[result(1), result(2), refusal, prompt])?;
    drop(journal);
    let read = read(&at)?.ok_or("no journal")?;
    let given: Vec<_> = (read.rows.iter())
        .filter_map(|row| match row {
            Line::Given(given) => Some((given.agent.0, given.call, given.said.clone())),
            _ => None,
        })
        .collect();
    let words = outcome.text.clone();
    let wanted = [
        (4, Some(CallId(2)), words),
        (4, Some(CallId(3)), "not here".to_owned()),
    ];
    assert_eq!(given, wanted);
    Ok(())
}
