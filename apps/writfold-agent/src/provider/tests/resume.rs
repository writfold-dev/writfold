//! A resumed session's model holds the conversation the live one had: the
//! next request is the same bytes, apart from the IDs that pair a call with
//! its output, which the journal does not keep.
use super::loopback::{ok, serve};
use super::*;
use crate::provider::{Endpoint, OpenAi, Secret};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Event, ModelChoice},
    id::AgentId,
    mock::{Canned, MemoryJournal, MockPolicy, MockTools, Reply as Said},
    replay::replay_in,
    tool::{Coverage, Kind},
};

type TestResult = Result<(), String>;
const MAIN: AgentId = AgentId::MAIN;

fn model(base: String) -> Result<OpenAi, String> {
    let endpoint = Endpoint::new(base, Secret::new(KEY.into())?);
    Ok(OpenAi::new(endpoint, "test-model".into()))
}

fn tools() -> MockTools {
    MockTools {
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
    }
}

/// Run `events` one after another against `replies`; the model and what was
/// journaled.
fn live(replies: &[&str], events: Vec<Event>) -> Result<(OpenAi, Vec<Event>), String> {
    let (base, _) = serve(replies.iter().map(|body| ok(body)).collect());
    let mut model = model(base)?;
    let (mut engine, _) = Engine::new();
    let (mut policy, mut journal) = (MockPolicy::default(), MemoryJournal::default());
    let (tools, mut driver) = (tools(), Driver::default());
    for event in events {
        driver.push(event);
        let mut ports = Ports {
            model: &mut model,
            policy: &mut policy,
            tools: &tools,
            journal: Some(&mut journal),
        };
        driver.settle(&mut engine, &mut ports, 1_000);
    }
    Ok((model, journal.events))
}

fn resumed(events: Vec<Event>) -> Result<OpenAi, String> {
    let mut fresh = model("http://127.0.0.1:1".into())?;
    let (engine, first) = Engine::new();
    replay_in(engine, first, events, &mut fresh);
    Ok(fresh)
}

/// The request, with each call ID replaced by its order of appearance and
/// each call's arguments read, not compared as text.
fn shape(model: &OpenAi) -> Result<Value, String> {
    let mut body: Value = serde_json::from_str(&model.body(MAIN)).map_err(|e| e.to_string())?;
    let mut ids: BTreeMap<String, usize> = BTreeMap::new();
    for item in body["input"].as_array_mut().ok_or("no input")? {
        if let Some(id) = item["call_id"].as_str().map(str::to_owned) {
            let next = ids.len();
            item["call_id"] = (*ids.entry(id).or_insert(next)).into();
        }
        if let Some(text) = item["arguments"].as_str().map(str::to_owned) {
            item["arguments"] = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        }
    }
    Ok(body)
}

fn prompt(text: &str) -> Event {
    Event::Prompt {
        agent: MAIN,
        text: text.into(),
        blocks: Vec::new(),
    }
}

#[test]
fn the_next_request_after_a_resume_is_the_one_the_live_session_would_send() -> TestResult {
    let (live, events) = live(
        &[CALL, TEXT, TEXT],
        vec![prompt("check the limit"), prompt("and again")],
    )?;
    let (was, is) = (shape(&live)?, shape(&resumed(events)?)?);
    assert_eq!(was, is);
    let text = is.to_string();
    for part in [
        "check the limit",
        "and again",
        "limit = 3",
        "Caf\u{e9} is open.",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    Ok(())
}

#[test]
fn a_rewound_prompt_and_a_failed_response_stay_out_of_a_resumed_conversation() -> TestResult {
    let rewind = Event::Rewind {
        agent: MAIN,
        keep: 1,
    };
    let (live, events) = live(
        &[TEXT, TEXT, FAILED],
        vec![prompt("one"), prompt("two"), rewind, prompt("three")],
    )?;
    let (was, is) = (shape(&live)?, shape(&resumed(events)?)?);
    assert_eq!(was, is);
    let text = is.to_string();
    assert!(text.contains("one") && text.contains("three") && !text.contains("\"two\""));
    Ok(())
}

#[test]
fn a_journal_cut_at_any_event_gives_a_conversation_the_provider_takes() -> TestResult {
    let (_, events) = live(
        &[CALL, TEXT, TEXT],
        vec![prompt("check the limit"), prompt("and again")],
    )?;
    for end in 0..=events.len() {
        let mut model = resumed(events[..end].to_vec())?;
        // The operator goes on: whatever was left open is answered.
        let next = [writfold_harness::event::Released::Prompt {
            text: "go on".into(),
            blocks: Vec::new(),
        }];
        model.history.release(MAIN, &next);
        let body = shape(&model)?;
        let items = body["input"].as_array().ok_or("no input")?;
        let of = |kind: &str| {
            (items.iter().filter(|item| item["type"] == kind))
                .map(|item| item["call_id"].clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            of("function_call"),
            of("function_call_output"),
            "cut at {end}"
        );
    }
    Ok(())
}

/// The chosen model and effort are in the requests after the choice and not
/// before, a model chosen without an effort sends no such field, and a
/// resumed session asks for the last one chosen (#848).
#[test]
fn a_chosen_model_is_in_the_next_request_and_after_a_resume() -> TestResult {
    let named = |body: &str| -> Result<(Value, Value), String> {
        let body: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
        Ok((body["model"].clone(), body["reasoning"].clone()))
    };
    let choose = |id: &str, effort: Option<&str>| {
        Event::Model(ModelChoice {
            id: id.into(),
            effort: effort.map(str::to_owned),
        })
    };
    let ask = || Event::Prompt {
        agent: MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    };
    let (base, seen) = serve([TEXT; 3].iter().map(|body| ok(body)).collect());
    let mut asked = model(base)?;
    let (mut engine, _) = Engine::new();
    let (mut policy, mut journal) = (MockPolicy::default(), MemoryJournal::default());
    let (tools, mut driver) = (tools(), Driver::default());
    for event in [
        ask(),
        choose("b", Some("high")),
        ask(),
        choose("c", None),
        ask(),
    ] {
        driver.push(event);
        let mut ports = Ports {
            model: &mut asked,
            policy: &mut policy,
            tools: &tools,
            journal: Some(&mut journal),
        };
        driver.settle(&mut engine, &mut ports, 1_000);
    }
    let bodies = seen.lock().map_err(|e| e.to_string())?.clone();
    let got: Result<Vec<_>, _> = bodies
        .iter()
        .map(|raw| named(raw.split_once("\r\n\r\n").map_or(raw, |(_, body)| body)))
        .collect();
    let want = [
        (json!("test-model"), Value::Null),
        (json!("b"), json!({"effort": "high"})),
        (json!("c"), Value::Null),
    ];
    assert_eq!(got?, want);
    let mut events = journal.events;
    events.push(choose("d", Some("low")));
    let again = resumed(events)?;
    assert_eq!(
        named(&again.body(MAIN))?,
        (json!("d"), json!({"effort": "low"}))
    );
    Ok(())
}
