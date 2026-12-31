//! Output items sent back (#912): whole, to who made them, and never else.
use super::loopback::{Reply, ok, serve};
use super::prefix::{parts, response};
use super::*;
use crate::provider::{Endpoint, OpenAi, Secret, redact};
use crate::providers::key::Held;
use serde_json::{Value, json};
use writfold_harness::{
    event::Released,
    id::AgentId,
    port::{Model, ModelStep},
};

type TestResult = Result<(), String>;
const MAIN: AgentId = AgentId::MAIN;

fn model(replies: Vec<Reply>) -> Result<(OpenAi, Asked), String> {
    let (base, seen) = serve(replies);
    let endpoint = Endpoint::new(base, Secret::new(KEY.into())?);
    Ok((OpenAi::new(endpoint, "test-model".into()), Asked(seen)))
}

struct Asked(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

impl Asked {
    fn input(&self, n: usize) -> Result<Vec<Value>, String> {
        let seen = self.0.lock().map_err(|e| e.to_string())?;
        let (input, rest) = parts(seen.get(n).ok_or("no such request")?)?;
        let body: Value = serde_json::from_str(&(input + &rest)).map_err(|e| e.to_string())?;
        body["input"]
            .as_array()
            .cloned()
            .ok_or_else(|| "no input".into())
    }
}

fn say(text: &str) -> Vec<Released> {
    vec![Released::Prompt {
        text: text.into(),
        blocks: Vec::new(),
    }]
}

fn kinds(input: &[Value]) -> Vec<&str> {
    (input.iter())
        .map(|item| {
            item["type"]
                .as_str()
                .or(item["role"].as_str())
                .unwrap_or("?")
        })
        .collect()
}

#[test]
fn every_output_item_goes_back_as_it_came_less_its_status() -> TestResult {
    let (mut model, asked) = model(vec![ok(&response(1, true, 1)), ok(TEXT)])?;
    let steps = model.next(MAIN, &say("one"));
    assert!(matches!(steps.first(), Some(ModelStep::Items { items, .. }) if items.len() == 3));
    model.next(MAIN, &[]);
    let input = asked.input(1)?;
    assert_eq!(
        kinds(&input),
        ["user", "reasoning", "message", "function_call"]
    );
    assert_eq!(
        input[1],
        json!({"type": "reasoning", "id": "rs_1", "summary": [], "encrypted_content": "opaque-1"})
    );
    assert_eq!(input[2]["phase"], "commentary");
    assert_eq!(input[3]["id"], "fc_1_0");
    Ok(())
}

#[test]
fn a_child_is_sent_none_of_its_parents_items() -> TestResult {
    let (mut model, asked) = model(vec![ok(&response(1, true, 0)), ok(TEXT)])?;
    model.next(MAIN, &say("one"));
    model.next(AgentId(1), &say("a task"));
    let text = Value::from(asked.input(1)?).to_string();
    assert!(
        !text.contains("opaque-1") && !text.contains("words 1"),
        "{text}"
    );
    Ok(())
}

/// Another model, another account and another provider each get the words
/// and not the items, once told.
#[test]
fn what_someone_else_made_is_dropped_and_said() -> TestResult {
    for change in ["model", "account", "provider"] {
        let (mut model, asked) = model(vec![ok(&response(1, true, 0)), ok(TEXT), ok(TEXT)])?;
        model.next(MAIN, &say("one"));
        let mut moved = None;
        match change {
            "model" => model.model = "another-model".into(),
            "account" => {
                let key = Secret::new("sk-another-account".into())?;
                model.endpoint.key = Held::at(key, &[&model.endpoint.base]);
            }
            _ => {
                let (base, seen) = serve(vec![ok(TEXT)]);
                let key = model.endpoint.key.secret().clone();
                model.endpoint.key = Held::at(key, &[&base]);
                model.endpoint.base = base;
                moved = Some(Asked(seen));
            }
        }
        let steps = model.next(MAIN, &say("two"));
        let told = |step: &ModelStep| matches!(step, ModelStep::Dropped(why) if why.starts_with("cache break: 2 "));
        assert!(steps.first().is_some_and(told), "{change}: {steps:?}");
        let input = match &moved {
            Some(there) => there.input(0)?,
            None => asked.input(1)?,
        };
        assert_eq!(kinds(&input), ["user", "message", "user"], "{change}");
        let text = Value::from(input).to_string();
        assert!(
            !text.contains("opaque-1") && !text.contains("msg_1"),
            "{change}: {text}"
        );
    }
    Ok(())
}

#[test]
fn a_refused_item_is_dropped_and_the_request_sent_once_more() -> TestResult {
    let refusal = || Reply {
        status: 400,
        head: String::new(),
        body: br#"{"error":{"message":"The encrypted content could not be verified."}}"#.to_vec(),
    };
    let (mut model, asked) = model(vec![ok(&response(1, true, 0)), refusal(), refusal()])?;
    model.next(MAIN, &say("one"));
    let again = model.next(MAIN, &say("two"));
    assert!(
        matches!(again.as_slice(), [ModelStep::Again(why)] if why.contains("could not be verified")),
        "{again:?}"
    );
    // The same refusal with nothing left to drop is a failure like any.
    let failed = model.next(MAIN, &[]);
    assert!(
        matches!(failed.as_slice(), [ModelStep::Failed(_)]),
        "{failed:?}"
    );
    assert!(
        !Value::from(asked.input(2)?)
            .to_string()
            .contains("opaque-1")
    );
    Ok(())
}

#[test]
fn a_recording_holds_no_reasoning() {
    let line = redact(
        r#"{"type":"reasoning","encrypted_content":"gAAAA-opaque_9=","summary":[]}"#,
        None,
    );
    assert_eq!(
        line,
        r#"{"type":"reasoning","encrypted_content":"[key]","summary":[]}"#
    );
}

/// The gap is timed here: none before an agent's first request, and no time
/// of day anywhere.
#[test]
fn a_reply_says_how_long_after_the_one_before_it_was_asked() -> TestResult {
    let (mut model, _) = model(vec![ok(TEXT), ok(TEXT), ok(TEXT)])?;
    let after = |steps: Vec<ModelStep>| {
        steps.iter().find_map(|step| match step {
            ModelStep::Usage(used) => Some(used.after),
            _ => None,
        })
    };
    assert_eq!(after(model.next(MAIN, &say("one"))), Some(None));
    assert_eq!(after(model.next(MAIN, &say("two"))), Some(Some(0)));
    let child = model.next(AgentId(1), &say("a task"));
    assert_eq!(after(child), Some(None));
    Ok(())
}

#[test]
fn a_model_switch_in_flight_does_not_relabel_calls_items_or_usage() -> TestResult {
    use writfold_harness::{event::ModelChoice, port::Flight};
    let reply = response(1, true, 1)
        .replace(r#""name":"read""#, r#""name":"kb""#)
        .replace(
            r#"{\"path\":\"src/config.rs\"}"#,
            r#"{\"line\":\"status\"}"#,
        );
    let (mut model, asked) = model(vec![ok(&reply), ok(TEXT)])?;
    let dir = writfold_runtime::testdir::Dir::new("usage-in-flight").map_err(|e| e.to_string())?;
    let path = dir.path().join("usage");
    model.set_record(crate::usage::Record::at(path.clone()));
    let Flight::Away(perform) = model.start(MAIN, &say("one")) else {
        return Err("the request did not leave".into());
    };
    model.choose(
        MAIN,
        &ModelChoice {
            id: "next-model".into(),
            effort: None,
        },
    );
    let steps = model.land(MAIN, perform());
    assert!(
        matches!(steps.last(), Some(ModelStep::Call { tool, args, .. })
        if tool == "kb" && args == r#"{"model":"test-model"}"#),
        "{steps:?}"
    );
    let usage = crate::usage::read::read(&path, "2026-12-22").unwrap_or_default();
    assert!(usage.models.contains_key("test-model") && !usage.models.contains_key("next-model"));
    let next = model.next(MAIN, &say("two"));
    assert!(
        matches!(next.first(), Some(ModelStep::Dropped(_))),
        "{next:?}"
    );
    assert!(
        !Value::from(asked.input(1)?)
            .to_string()
            .contains("opaque-1")
    );
    Ok(())
}

#[test]
fn a_wire_answer_inspected_then_withdrawn_leaves_no_history_or_usage() -> TestResult {
    use writfold_harness::{
        port::{Flight, Landed},
        tool::Kind,
    };
    let reply = response(1, true, 1)
        .replace(r#""name":"read""#, r#""name":"commit""#)
        .replace(
            r#"{\"path\":\"src/config.rs\"}"#,
            r#"{\"message\":\"fix\",\"paths\":[\"x\"]}"#,
        );
    let (mut model, asked) = model(vec![ok(&reply), ok(TEXT)])?;
    let dir = writfold_runtime::testdir::Dir::new("usage-withdrawn").map_err(|e| e.to_string())?;
    let path = dir.path().join("usage");
    model.set_record(crate::usage::Record::at(path.clone()));
    let Flight::Away(perform) = model.start(MAIN, &say("one")) else {
        return Err("the request did not leave".into());
    };
    let Landed::Wire(wire) = perform() else {
        return Err("no wire answer".into());
    };
    let calls = model.preview_wire(MAIN, wire.as_ref());
    assert!(
        matches!(
            calls.as_deref(),
            Some([ModelStep::Call {
                kind: Kind::Commit,
                ..
            }])
        ),
        "{calls:?}"
    );
    model.withdraw(MAIN);
    assert!(model.land(MAIN, Landed::Wire(wire)).is_empty());
    assert!(!path.exists());
    model.next(MAIN, &say("two"));
    assert_eq!(kinds(&asked.input(1)?), ["user", "user"]);
    Ok(())
}
