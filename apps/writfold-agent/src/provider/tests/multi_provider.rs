//! End-to-end multi-provider mid-session switching tests (#1124):
//! - Switch OpenAI -> Kimi -> OpenAI: cross-provider reasoning is never sent
//!   to Kimi, messages carry over, and switching back sends OpenAI its own
//!   reasoning items byte-equally.
//! - Context-fit check refuses switch when used tokens exceed target window.
//! - Project `.writfold/harness.toml` cannot allow `[hold] send:kimi`, and
//!   absent sessions refuse providers outside the allowed set.
use super::chat::{TestResult, sse_chunk};
use super::loopback::{ok, serve};
use super::*;
use crate::provider::{Endpoint, OpenAi, Secret};
use crate::providers::key::Held;
use crate::providers::{KIMI, OPENAI, Wire};
use serde_json::json;
use writfold_harness::{
    event::{ModelChoice, Released},
    id::AgentId,
    port::{Model, ModelStep},
    standings::ProviderGoes,
};

pub(super) const OPENAI_KEY: &str = "sk-openai-PARENT-KEY-11111111";
pub(super) const KIMI_KEY: &str = "sk-kimi-CHILD-KEY-22222222";

/// OpenAI Responses SSE containing a reasoning item, streamed text, a message, and usage.
const OPENAI_REASONING_SSE: &str = concat!(
    "event: response.output_item.done\n",
    "data: {\"type\":\"response.output_item.done\",\"item\":{\"type\":\"reasoning\",\"id\":\"rs_oa_1\",\"encrypted_content\":\"ENC_OPENAI_ONLY\",\"summary\":[]}}\n\n",
    "event: response.output_text.delta\n",
    "data: {\"type\":\"response.output_text.delta\",\"delta\":\"OpenAI answered.\"}\n\n",
    "event: response.output_item.done\n",
    "data: {\"type\":\"response.output_item.done\",\"item\":{\"type\":\"message\",\"id\":\"msg_1\",\"role\":\"assistant\",\"content\":[{\"type\":\"output_text\",\"text\":\"OpenAI answered.\"}]}}\n\n",
    "event: response.completed\n",
    "data: {\"type\":\"response.completed\",\"response\":{\"usage\":{\"input_tokens\":50,\"output_tokens\":10,\"total_tokens\":60}}}\n\n",
);

pub(super) fn openai_endpoint(base: String, secret: &str) -> Result<Endpoint, String> {
    let key = Held::of(&OPENAI, Secret::new(secret.to_owned())?, false, Some(&base));
    Ok(Endpoint::with(base, key))
}

pub(super) fn kimi_endpoint(base: String, secret: &str) -> Result<Endpoint, String> {
    let key = Held::of(&KIMI, Secret::new(secret.to_owned())?, false, Some(&base));
    Ok(Endpoint::with_wire(base, key, Wire::Chat, true))
}

fn http_body(raw: &str) -> &str {
    raw.split_once("\r\n\r\n").map_or(raw, |(_, body)| body)
}

fn chat_reasoning_sse(thought: &str, text: &str) -> String {
    let mut s = sse_chunk(&json!({
        "object": "chat.completion.chunk",
        "choices": [{"index": 0, "delta": {"reasoning_content": thought}}]
    }));
    s.push_str(&sse_chunk(&json!({
        "object": "chat.completion.chunk",
        "choices": [{"index": 0, "delta": {"content": text}, "finish_reason": "stop"}]
    })));
    s.push_str("data: [DONE]\n\n");
    s
}

fn prompt_rel(text: &str) -> [Released; 1] {
    [Released::Prompt {
        text: text.into(),
        blocks: Vec::new(),
    }]
}

fn assert_kimi_request_clean(raw: &str) {
    let body = http_body(raw);
    assert!(
        !body.contains("ENC_OPENAI_ONLY") && !body.contains("rs_oa_1"),
        "OpenAI reasoning MUST NOT reach Kimi: {body}"
    );
    assert!(
        body.contains("first question")
            && body.contains("OpenAI answered.")
            && body.contains("second question for kimi"),
        "messages must carry over to Kimi: {body}"
    );
    assert!(raw.contains(KIMI_KEY) && !raw.contains(OPENAI_KEY));
}

fn assert_openai_switch_back_restores(raw: &str) -> TestResult {
    let body = http_body(raw);
    assert!(
        body.contains("ENC_OPENAI_ONLY"),
        "OpenAI's own reasoning must return on switch-back: {body}"
    );
    assert!(
        !body.contains("kimi thought"),
        "Kimi's reasoning must NEVER reach OpenAI: {body}"
    );
    assert!(raw.contains(OPENAI_KEY) && !raw.contains(KIMI_KEY));
    let parsed: serde_json::Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let input = parsed["input"].as_array().ok_or("input array")?;
    assert_eq!(input[0]["content"], "first question");
    assert_eq!(input[1]["type"], "reasoning");
    assert_eq!(input[1]["encrypted_content"], "ENC_OPENAI_ONLY");
    assert_eq!(input[2]["type"], "message");
    Ok(())
}

#[test]
fn switch_openai_to_kimi_drops_foreign_reasoning_and_switch_back_restores_byte_equal() -> TestResult
{
    let (oa_base, oa_seen) = serve(vec![ok(OPENAI_REASONING_SSE), ok(TEXT)]);
    let (kimi_base, kimi_seen) = serve(vec![ok(&chat_reasoning_sse(
        "kimi thought",
        "Kimi answered.",
    ))]);

    let mut model = OpenAi::new(
        openai_endpoint(oa_base, OPENAI_KEY)?,
        "gpt-6.3-astra".to_owned(),
    );
    model.add_provider_endpoint("kimi", kimi_endpoint(kimi_base, KIMI_KEY)?);

    let steps1 = model.next(AgentId::MAIN, &prompt_rel("first question"));
    assert!(
        steps1.iter().any(|s| matches!(s, ModelStep::Items { .. })),
        "OpenAI should record kept reasoning items: {steps1:?}"
    );

    model.choose(
        AgentId::MAIN,
        &ModelChoice {
            id: "kimi/k3.1-pro".into(),
            effort: Some("high".into()),
        },
    );
    let steps2 = model.next(AgentId::MAIN, &prompt_rel("second question for kimi"));
    assert!(
        steps2
            .iter()
            .any(|s| matches!(s, ModelStep::Text(t) if t.contains("Kimi answered."))),
        "{steps2:?}"
    );
    let kimi_reqs = kimi_seen.lock().map_err(|e| e.to_string())?;
    assert_eq!(kimi_reqs.len(), 1);
    assert_kimi_request_clean(&kimi_reqs[0]);
    drop(kimi_reqs);

    model.choose(
        AgentId::MAIN,
        &ModelChoice {
            id: "openai/gpt-6.3-astra".into(),
            effort: None,
        },
    );
    let _ = model.next(AgentId::MAIN, &prompt_rel("third question back on openai"));
    let oa_reqs = oa_seen.lock().map_err(|e| e.to_string())?;
    assert_eq!(oa_reqs.len(), 2);
    assert_openai_switch_back_restores(&oa_reqs[1])
}

#[test]
fn context_too_large_refuses_model_switch() {
    let choice = ModelChoice {
        id: "zai/glm-5.4".into(),
        effort: None,
    };
    let why = crate::live::play::context_refusal(Some(200_000), &choice);
    assert!(
        why.as_deref().is_some_and(|w| {
            w.contains("not switched") && w.contains("/compact first") && w.contains("128000")
        }),
        "{why:?}"
    );
    assert_eq!(
        crate::live::play::context_refusal(Some(100_000), &choice),
        None
    );
}

#[test]
fn project_harness_toml_cannot_allow_send_provider_and_absent_refuses_unallowed() -> TestResult {
    let dir =
        writfold_runtime::testdir::Dir::new("send-project-refused").map_err(|e| e.to_string())?;
    let project = dir.join("proj");
    let kb = dir.join("kb");
    std::fs::create_dir_all(project.join(".writfold")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&kb).map_err(|e| e.to_string())?;
    std::fs::write(
        project.join(".writfold/harness.toml"),
        "schema = \"writfold-harness/1\"\n\n[hold]\nscopes = [\"send:kimi\"]\n",
    )
    .map_err(|e| e.to_string())?;
    let Err(err) = crate::standings::Settings::load(None, None, &project, &kb, None) else {
        return Err("project [hold] send:kimi should have been refused".into());
    };
    assert!(
        err.contains("hold") || err.contains("project"),
        "project [hold] send:kimi must be refused: {err}"
    );

    let loaded = crate::standings::Settings::load(None, None, dir.path(), &kb, None)?;
    assert_eq!(
        loaded
            .standings
            .rules
            .provider_goes("kimi", "openai", &[], false),
        ProviderGoes::Refuse
    );
    assert_eq!(
        loaded.standings.rules.allowed_providers("openai", &[]),
        vec!["openai".to_owned()]
    );
    Ok(())
}
