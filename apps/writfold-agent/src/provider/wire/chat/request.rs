//! Deterministic Chat Completions request serialization (#1121):
//! fixed key order (`BTreeMap`-backed JSON objects), whole conversation as
//! `messages`, tools as `functions`, `tool` messages keyed by `tool_call_id`,
//! `stream: true` + `stream_options: {"include_usage": true}`.
//! Reasoning text is sent back ONLY when the provider row's `keeps` is true
//! AND the kept item carries this provider/account/model's mark; reasoning is
//! NEVER sent to another provider.
use crate::provider::{OpenAi, history::Item, pictures::HeldPic, replayed::Kept};
use crate::providers::models::{self, EffortWire};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use writfold_core::native::picture::{For, Sent, Takes, Why, carry};
use writfold_harness::{id::AgentId, tool::picture::words_for};

/// Render the deterministic Chat Completions JSON body for `agent`'s turn.
pub fn body(openai: &OpenAi, agent: AgentId) -> String {
    let (model, effort) = openai.named(agent);
    let takes = models::takes(model);
    let empty = BTreeMap::new();
    let bytes = openai
        .sent
        .get(&agent)
        .map_or(&empty, |sent| &sent.prepared.bytes);
    let instructions = if openai.listing.grants.contains_key(&agent) {
        crate::provider::brief::CHILD_INSTRUCTIONS
    } else {
        crate::provider::brief::INSTRUCTIONS
    };
    let system_text = match openai.brief_for(agent) {
        Some(row) if !row.is_empty() => format!("{instructions}\n\n{row}"),
        _ => instructions.to_owned(),
    };
    let mut messages = vec![json!({"role": "system", "content": system_text})];
    let items = openai.history.items_slice(agent);
    let kept = openai.history.kept_slice(agent);
    let (_, keeps) = openai.wire_for(agent);
    let owner = openai
        .sent
        .get(&agent)
        .and_then(|s| s.owner.clone())
        .or_else(|| openai.owner_hash(agent));
    push_messages(
        &mut messages,
        items,
        kept,
        (keeps, owner.as_ref()),
        (takes, bytes),
    );
    let tools = chat_tools(openai.listing.offered(agent, false));
    let mut root = Map::new();
    root.insert("messages".to_owned(), Value::Array(messages));
    root.insert("model".to_owned(), Value::String(model.to_owned()));
    root.insert("stream".to_owned(), Value::Bool(true));
    root.insert("stream_options".to_owned(), json!({"include_usage": true}));
    if !tools.is_empty() {
        root.insert("tools".to_owned(), Value::Array(tools));
    }
    if let Some(word) = effort {
        apply_effort(&mut root, model, word);
    }
    Value::Object(root).to_string()
}

/// Render a Chat Completions summary request for context compaction.
pub fn digest_body(model: &str, instructions: &str, text: &str) -> String {
    let mut root = Map::new();
    root.insert(
        "messages".to_owned(),
        json!([
            {"role": "system", "content": instructions},
            {"role": "user", "content": text},
        ]),
    );
    root.insert("model".to_owned(), Value::String(model.to_owned()));
    root.insert("stream".to_owned(), Value::Bool(true));
    root.insert("stream_options".to_owned(), json!({"include_usage": true}));
    Value::Object(root).to_string()
}

/// Encode effort/thinking parameter according to the model's wire shape.
fn apply_effort(root: &mut Map<String, Value>, model: &str, word: &str) {
    match models::effort_wire(model) {
        EffortWire::ThinkingSwitch => {
            let mode = if word == "none" {
                "disabled"
            } else {
                "enabled"
            };
            root.insert("thinking".to_owned(), json!({"type": mode}));
        }
        EffortWire::Responses | EffortWire::ReasoningEffort => {
            root.insert(
                "reasoning_effort".to_owned(),
                Value::String(word.to_owned()),
            );
        }
    }
}

/// Convert Responses-format tool definitions into Chat Completions `function` wrappers.
pub fn chat_tools(definitions: Vec<Value>) -> Vec<Value> {
    definitions
        .into_iter()
        .filter_map(|def| {
            let name = def["name"].as_str()?.to_owned();
            let mut func = Map::new();
            func.insert("name".to_owned(), Value::String(name));
            if let Some(desc) = def.get("description").and_then(Value::as_str) {
                func.insert("description".to_owned(), Value::String(desc.to_owned()));
            }
            if let Some(params) = def.get("parameters") {
                func.insert("parameters".to_owned(), params.clone());
            }
            let mut wrapper = Map::new();
            wrapper.insert("type".to_owned(), Value::String("function".to_owned()));
            wrapper.insert("function".to_owned(), Value::Object(func));
            Some(Value::Object(wrapper))
        })
        .collect()
}

/// Convert conversation `items` + `kept` into Chat Completions `messages`.
fn push_messages(
    out: &mut Vec<Value>,
    items: &[Item],
    kept: &[Kept],
    (keeps, owner): (bool, Option<&sha2::Sha256>),
    (takes, bytes): (Takes, &BTreeMap<String, Vec<u8>>),
) {
    let mut at = 0;
    while let Some(item) = items.get(at) {
        match item {
            Item::Said(_) | Item::Call { .. } => {
                let (msg, consumed) = group_assistant(items, at, kept, keeps, owner);
                out.push(msg);
                at = at.saturating_add(consumed);
            }
            Item::Output {
                id,
                text,
                pictures,
                meta,
            } => {
                let content =
                    encode_chat_content(Item::wire_text(text, meta), pictures, takes, bytes);
                out.push(json!({
                    "role": "tool",
                    "tool_call_id": id,
                    "content": content,
                }));
                at = at.saturating_add(1);
            }
            Item::Prompt(text) | Item::Left(text) => {
                out.push(json!({"role": "user", "content": text}));
                at = at.saturating_add(1);
            }
            Item::User { text, meta } => {
                out.push(json!({"role": "user", "content": Item::wire_text(text, meta)}));
                at = at.saturating_add(1);
            }
            Item::Attached {
                text,
                pictures,
                meta,
            } => {
                let content =
                    encode_chat_content(Item::wire_text(text, meta), pictures, takes, bytes);
                out.push(json!({"role": "user", "content": content}));
                at = at.saturating_add(1);
            }
            Item::Start(rows, row_at) => {
                let (source, text) = rows.get(*row_at).cloned().unwrap_or_default();
                out.push(json!({"role": "user", "content": format!("[{source}] {text}")}));
                at = at.saturating_add(1);
            }
        }
    }
}

/// Group one assistant turn (`Said` + zero or more `Call`s, or `Call`s alone)
/// into one Chat Completions `assistant` message.
fn group_assistant(
    items: &[Item],
    start: usize,
    kept: &[Kept],
    keeps: bool,
    owner: Option<&sha2::Sha256>,
) -> (Value, usize) {
    let mut text: Option<&str> = None;
    let mut idx = start;
    if let Some(Item::Said(said)) = items.get(idx) {
        text = Some(said.as_str());
        idx = idx.saturating_add(1);
    }
    let mut calls = Vec::new();
    while let Some(Item::Call {
        id,
        name,
        arguments,
    }) = items.get(idx)
    {
        calls.push(json!({
            "id": id,
            "type": "function",
            "function": {
                "name": name,
                "arguments": arguments,
            }
        }));
        idx = idx.saturating_add(1);
    }
    let mut msg = Map::new();
    msg.insert("role".to_owned(), Value::String("assistant".to_owned()));
    match text {
        Some(said) => {
            msg.insert("content".to_owned(), Value::String(said.to_owned()));
        }
        None if !calls.is_empty() => {
            msg.insert("content".to_owned(), Value::Null);
        }
        None => {
            msg.insert("content".to_owned(), Value::String(String::new()));
        }
    }
    if !calls.is_empty() {
        msg.insert("tool_calls".to_owned(), Value::Array(calls));
    }
    if keeps && let Some(reasoning) = kept_reasoning(kept, start, owner) {
        msg.insert("reasoning_content".to_owned(), Value::String(reasoning));
    }
    (Value::Object(msg), idx.saturating_sub(start).max(1))
}

/// Extract `reasoning_content` ONLY from an owner-verified `chat_assistant`
/// kept item at `start`. Never reads Responses-format reasoning items or
/// another provider/account's kept items (#1124).
fn kept_reasoning(kept: &[Kept], start: usize, owner: Option<&sha2::Sha256>) -> Option<String> {
    let entry = kept.iter().find(|k| {
        k.at == start
            && owner.is_none_or(|o| k.mark == crate::provider::replayed::mark(o, &k.items))
    })?;
    for raw in &entry.items {
        let Ok(value) = serde_json::from_str::<Value>(raw) else {
            continue;
        };
        if value["type"] == "chat_assistant"
            && let Some(text) = value["reasoning_content"].as_str()
            && !text.is_empty()
        {
            return Some(text.to_owned());
        }
    }
    None
}

/// Inline image content part in Chat Completions format (`image_url` data URI).
fn chat_inline_image(png_bytes: &[u8]) -> Value {
    let encoded = crate::auth::b64::encode_standard(png_bytes);
    json!({
        "type": "image_url",
        "image_url": {
            "url": format!("data:image/png;base64,{encoded}"),
            "detail": crate::pictures::IMAGE_DETAIL,
        }
    })
}

/// Encode turn content for Chat Completions using `native::picture::carry`.
fn encode_chat_content(
    text: &str,
    pics: &[HeldPic],
    takes: Takes,
    bytes_map: &BTreeMap<String, Vec<u8>>,
) -> Value {
    if pics.is_empty() {
        return Value::String(text.to_owned());
    }
    let mut combined = text.to_owned();
    let mut images = Vec::new();
    for pic in pics {
        match carry(For::Turn, takes, pic.standing) {
            Sent::Bytes => {
                if let Some(bytes) = bytes_map.get(&pic.meta.digest) {
                    images.push(chat_inline_image(bytes));
                } else {
                    append_line(
                        &mut combined,
                        &words_for(Why::Missing, &pic.meta.path, None),
                    );
                }
            }
            Sent::Words(why) => {
                append_line(
                    &mut combined,
                    &words_for(why, &pic.meta.path, pic.refused_status),
                );
            }
        }
    }
    if images.is_empty() {
        return Value::String(combined);
    }
    let mut parts = Vec::with_capacity(1 + images.len());
    parts.push(json!({"type": "text", "text": combined}));
    parts.extend(images);
    Value::Array(parts)
}

fn append_line(out: &mut String, line: &str) {
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(line);
}
