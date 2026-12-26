//! The cache key (#990): off unless switched on, a digest, the same for one
//! agent of one session, another for a child and for another session.
use super::*;
use crate::provider::{Endpoint, OpenAi, Secret};
use serde_json::Value;
use writfold_harness::{id::AgentId, port::Model};

type TestResult = Result<(), String>;
const SESSION: &str = "my-own-name";

fn model(keyed: bool, session: &str) -> Result<OpenAi, String> {
    let endpoint = Endpoint::new("http://unused".to_owned(), Secret::new(KEY.into())?);
    let mut model = OpenAi::new(endpoint, "test-model".into());
    model.keyed = keyed;
    model.session(session);
    Ok(model)
}

fn key(model: &OpenAi, agent: AgentId) -> Result<Option<String>, String> {
    let body: Value = serde_json::from_str(&model.body(agent)).map_err(|e| e.to_string())?;
    Ok(body["prompt_cache_key"].as_str().map(str::to_owned))
}

#[test]
fn a_key_is_sent_only_when_switched_on_and_names_nothing() -> TestResult {
    let (main, child) = (AgentId::MAIN, AgentId(1));
    assert_eq!(key(&model(false, SESSION)?, main)?, None);
    let on = model(true, SESSION)?;
    let of_main = key(&on, main)?.ok_or("no key")?;
    let of_child = key(&on, child)?.ok_or("no key for a child")?;
    let other = key(&model(true, "another")?, main)?.ok_or("no key")?;
    assert_eq!(Some(&of_main), key(&model(true, SESSION)?, main)?.as_ref());
    assert!(of_main != of_child && of_main != other, "{of_main}");
    assert_eq!(of_main.len(), 32);
    assert!(of_main.bytes().all(|b| b.is_ascii_hexdigit()), "{of_main}");
    Ok(())
}
