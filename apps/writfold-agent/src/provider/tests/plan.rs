//! Requests that use a ChatGPT plan: what is sent, what comes back, and
//! where the token may go.
use super::loopback::{Reply, ok, serve};
use super::*;
use crate::auth::credential::tests::{SENTINEL, chatgpt};
use crate::auth::store::Store;
use crate::auth::tests::Tmp;
use crate::auth::{OPENAI, Source};
use crate::provider::tape::Tape;
use crate::provider::{Endpoint, OpenAi, Secret};
use serde_json::Value;
use std::sync::Arc;
use writfold_harness::event::Released;
use writfold_harness::id::AgentId;
use writfold_harness::port::{Model, ModelStep};

type TestResult = Result<(), String>;

/// A model signed in with ChatGPT, talking to `base`.
fn model(tmp: &Tmp, base: String) -> Result<OpenAi, String> {
    let store = Store::at(tmp.path().join("auth.json"));
    let source = Source::with(OPENAI, Some(store), Arc::new(|_| None), || 1_000, None);
    source.sign_in(&chatgpt(9_000, None)?)?;
    let endpoint = Endpoint::new(base, Secret::new(KEY.into())?);
    let mut made = OpenAi::new(endpoint, "test-model".into());
    made.source = Some(source);
    Ok(made)
}

fn prompt() -> Vec<Released> {
    vec![Released::Prompt {
        text: "read it".into(),
        blocks: Vec::new(),
    }]
}

fn body(raw: &str) -> Result<Value, String> {
    let (_, body) = raw.split_once("\r\n\r\n").ok_or("no body")?;
    serde_json::from_str(body).map_err(|e| e.to_string())
}

fn why(steps: &[ModelStep]) -> String {
    match steps.last() {
        Some(ModelStep::Failed(why)) => why.clone(),
        other => format!("not a failure: {other:?}"),
    }
}

#[test]
fn the_token_is_the_bearer_the_tools_are_grouped_and_a_replayed_call_names_its_group() -> TestResult
{
    let tmp = Tmp::new("plan-wire")?;
    let (base, seen) = serve(vec![ok(CALL), ok(TEXT)]);
    let mut model = model(&tmp, base)?;
    model.next(AgentId(0), &prompt());
    model.next(AgentId(0), &[]);
    let seen = seen.lock().map_err(|e| e.to_string())?.clone();
    assert!(seen[0].contains(&format!("Bearer {SENTINEL}")));
    let first = body(&seen[0])?;
    let groups = first["tools"].as_array().ok_or("no tools")?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0]["type"], "namespace");
    let held = groups[0]["tools"].as_array().ok_or("an empty group")?;
    assert_eq!(held.len(), crate::provider::tools::definitions().len());
    // The route refuses a request that has any of these.
    for field in [
        "max_output_tokens",
        "temperature",
        "truncation",
        "user",
        "metadata",
    ] {
        assert!(first.get(field).is_none(), "{field}");
    }
    let second = body(&seen[1])?;
    let items = second["input"].as_array().ok_or("no input")?;
    let call = items.iter().find(|item| item["type"] == "function_call");
    assert_eq!(call.ok_or("no call")?["namespace"], groups[0]["name"]);
    Ok(())
}

#[test]
fn a_spent_plan_is_said_with_where_to_look_and_is_not_asked_again() -> TestResult {
    let tmp = Tmp::new("plan-spent")?;
    let code = "subscription_sharing_usage_limit_exceeded";
    let limit = format!(r#"{{"error":{{"code":"{code}","message":"Resets at 14:00."}}}}"#);
    let (base, seen) = serve(vec![
        Reply {
            status: 429,
            head: String::new(),
            body: limit.into_bytes(),
        },
        ok(TEXT),
    ]);
    let said = why(&model(&tmp, base)?.next(AgentId(0), &prompt()));
    assert!(said.contains(crate::auth::USAGE), "{said}");
    assert!(said.contains("Resets at 14:00."), "its own words: {said}");
    assert!(crate::provider::plan::over_limit(&said), "{said}");
    assert_eq!(seen.lock().map_err(|e| e.to_string())?.len(), 1);
    // The same limit, reached in the middle of an answer.
    let event = format!(
        "event: response.failed\ndata: {{\"type\":\"response.failed\",\"response\":{{\"error\":{{\"code\":\"{code}\"}}}}}}\n\n"
    );
    let (base, _) = serve(vec![ok(&event)]);
    let said = why(&model(&tmp, base)?.next(AgentId(0), &prompt()));
    assert!(said.contains(crate::auth::USAGE), "{said}");
    Ok(())
}

#[test]
fn a_model_the_plan_does_not_offer_is_answered_with_the_ones_it_does() -> TestResult {
    let tmp = Tmp::new("plan-models")?;
    let (base, _) = serve(vec![
        Reply {
            status: 400,
            head: String::new(),
            body: br#"{"detail":"The model is not supported"}"#.to_vec(),
        },
        ok(
            r#"{"models":[{"slug":"gpt-a","visibility":"list"},{"slug":"gpt-b","visibility":"hide"}]}"#,
        ),
    ]);
    let said = why(&model(&tmp, base)?.next(AgentId(0), &prompt()));
    assert!(
        said.contains("not supported") && said.contains("gpt-a") && said.contains("/model"),
        "{said}"
    );
    assert!(!said.contains("gpt-b"), "{said}");
    Ok(())
}

#[test]
fn a_chatgpt_token_is_sent_to_no_other_provider() -> TestResult {
    let tmp = Tmp::new("plan-elsewhere")?;
    let mut model = model(&tmp, "https://other.invalid/v1".into())?;
    let said = why(&model.next(AgentId(0), &prompt()));
    assert!(said.contains("OPENAI_BASE_URL"), "{said}");
    Ok(())
}

#[test]
fn a_recorded_plan_session_replays_with_no_sign_in() -> TestResult {
    let tmp = Tmp::new("plan-tape")?;
    let path = tmp.path().join("tape.jsonl");
    let (base, _) = serve(vec![ok(TEXT)]);
    let mut live = model(&tmp, base)?;
    live.tape = Tape::record(&path)?;
    let first = live.next(AgentId(0), &prompt());
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    assert!(!text.contains(SENTINEL), "the token is in the recording");
    let endpoint = Endpoint::new("http://127.0.0.1:1".into(), Secret::new(KEY.into())?);
    let mut again = OpenAi::new(endpoint, "test-model".into());
    again.tape = Tape::replay(&path)?;
    assert_eq!(again.next(AgentId(0), &prompt()), first);
    Ok(())
}
