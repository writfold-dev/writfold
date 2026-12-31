//! Incremental Chat Completions SSE chunk parser (#1121):
//! parses `chat.completion.chunk` frames until `[DONE]`, gathering text deltas,
//! reasoning deltas, incremental tool calls by `index`, and final-chunk usage
//! counts (cached input ONLY when reported, never fabricated as zero).
use crate::provider::{
    sse::Frame,
    stream::{Called, Cut, Reply},
};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use writfold_harness::event::Used;

#[derive(Clone, Debug, Default)]
struct PartialCall {
    id: String,
    name: String,
    arguments: String,
}

/// Incremental Chat Completions stream reader.
#[derive(Debug, Default)]
pub struct Reader {
    keeps: bool,
    text: String,
    reasoning: String,
    calls: BTreeMap<usize, PartialCall>,
    arrived: Option<Used>,
    last: Option<Value>,
    finish_reason: Option<String>,
    saw_done: bool,
    saw_chunk: bool,
    error: Option<String>,
}

impl Reader {
    pub fn new(keeps: bool) -> Self {
        Reader {
            keeps,
            ..Reader::default()
        }
    }

    /// Feed one SSE frame. Frames after `[DONE]` or an error are ignored.
    pub fn frame(&mut self, frame: &Frame) {
        if self.saw_done || self.error.is_some() {
            return;
        }
        let data = frame.data.trim();
        if data == "[DONE]" {
            self.saw_done = true;
            return;
        }
        let Ok(value) = serde_json::from_str::<Value>(data) else {
            return;
        };
        if let Some(err) = value.get("error").filter(|v| !v.is_null()) {
            self.error = Some(format!("the provider sent an error: {}", error_text(err)));
            return;
        }
        self.saw_chunk = true;
        if let Some(usage) = value.get("usage").filter(|u| u.is_object()) {
            self.arrived = Some(parse_usage(usage));
        }
        self.last = Some(value.clone());
        let Some(choice) = value["choices"].as_array().and_then(|arr| arr.first()) else {
            return;
        };
        if let Some(delta) = choice.get("delta") {
            self.read_delta(delta);
        }
        if let Some(reason) = choice["finish_reason"].as_str()
            && !reason.is_empty()
        {
            self.finish_reason = Some(reason.to_owned());
        }
    }

    fn read_delta(&mut self, delta: &Value) {
        if let Some(content) = delta["content"].as_str() {
            self.text.push_str(content);
        }
        let thinking = delta["reasoning_content"]
            .as_str()
            .or_else(|| delta["reasoning"].as_str());
        if let Some(thinking) = thinking {
            self.reasoning.push_str(thinking);
        }
        let Some(tool_calls) = delta["tool_calls"].as_array() else {
            return;
        };
        for tc in tool_calls {
            let index = tc["index"].as_u64().map_or(0, |n| n as usize);
            let entry = self.calls.entry(index).or_default();
            if let Some(id) = tc["id"].as_str()
                && !id.is_empty()
            {
                entry.id = id.to_owned();
            }
            if let Some(func) = tc.get("function") {
                if let Some(name) = func["name"].as_str()
                    && !name.is_empty()
                {
                    entry.name.push_str(name);
                }
                if let Some(args) = func["arguments"].as_str() {
                    entry.arguments.push_str(args);
                }
            }
        }
    }

    /// Usage reported on the stream, if any arrived.
    pub fn arrived(&self) -> Option<Used> {
        self.arrived
    }

    /// Last JSON chunk received.
    pub fn last(&self) -> Option<&Value> {
        self.last.as_ref()
    }

    /// Finish reading the stream. A cut stream or missing completion marker
    /// returns `Err(Cut)` and drops every partial tool call.
    pub fn finish(self, cut: Option<String>) -> Result<Reply, Cut> {
        let text = self.text.clone();
        if let Some(reason) = self.error {
            return Err(Cut { text, reason });
        }
        if !self.saw_done {
            if let Some(reason) = cut {
                return Err(Cut { text, reason });
            }
            if self.finish_reason.is_none() {
                return Err(Cut {
                    text,
                    reason: "the stream ended before the response completed".to_owned(),
                });
            }
        }
        if let Some(reason) = &self.finish_reason
            && matches!(reason.as_str(), "length" | "content_filter")
        {
            return Err(Cut {
                text,
                reason: format!("the response was cut off ({reason})"),
            });
        }
        if !self.saw_chunk {
            return Err(Cut {
                text,
                reason: "the stream ended before the response completed".to_owned(),
            });
        }
        let calls: Vec<Called> = self
            .calls
            .into_values()
            .map(|part| Called {
                id: part.id,
                name: part.name,
                arguments: part.arguments,
            })
            .collect();
        let items = kept_items(self.keeps, &self.text, &self.reasoning, &calls);
        Ok(Reply {
            text: self.text,
            calls,
            used: self.arrived.unwrap_or_default(),
            items,
        })
    }
}

/// Build the kept assistant item ONLY when `keeps` is true and reasoning text arrived.
fn kept_items(keeps: bool, text: &str, reasoning: &str, calls: &[Called]) -> Vec<String> {
    if !keeps || reasoning.is_empty() {
        return Vec::new();
    }
    let mut item = Map::new();
    item.insert(
        "type".to_owned(),
        Value::String("chat_assistant".to_owned()),
    );
    item.insert("role".to_owned(), Value::String("assistant".to_owned()));
    if !text.is_empty() {
        item.insert("content".to_owned(), Value::String(text.to_owned()));
    }
    item.insert(
        "reasoning_content".to_owned(),
        Value::String(reasoning.to_owned()),
    );
    if !calls.is_empty() {
        let tc: Vec<Value> = calls
            .iter()
            .map(|c| {
                json!({
                    "id": c.id,
                    "type": "function",
                    "function": {"name": c.name, "arguments": c.arguments},
                })
            })
            .collect();
        item.insert("tool_calls".to_owned(), Value::Array(tc));
    }
    vec![Value::Object(item).to_string()]
}

/// Parse Chat Completions `usage` object. Any field the provider did not
/// report stays `None` — cached input is NEVER fabricated as zero.
pub fn parse_usage(usage: &Value) -> Used {
    let input = usage["prompt_tokens"]
        .as_u64()
        .or_else(|| usage["input_tokens"].as_u64());
    let output = usage["completion_tokens"]
        .as_u64()
        .or_else(|| usage["output_tokens"].as_u64());
    let parts = || Some(input?.saturating_add(output?));
    let cached = usage["prompt_tokens_details"]["cached_tokens"]
        .as_u64()
        .or_else(|| usage["cached_tokens"].as_u64());
    let written = usage["prompt_tokens_details"]["cache_creation_tokens"]
        .as_u64()
        .or_else(|| usage["cache_creation_input_tokens"].as_u64());
    Used {
        total: usage["total_tokens"].as_u64().or_else(parts),
        input,
        cached,
        written,
        output,
        after: None,
    }
}

fn error_text(err: &Value) -> String {
    let said = err["message"]
        .as_str()
        .or_else(|| err.as_str())
        .unwrap_or("no message");
    said.chars().take(300).collect()
}

/// Extract live text deltas for the terminal tap while streaming.
/// Reasoning text is NOT emitted into assistant text deltas.
pub fn words(frame: &Frame) -> (Option<String>, bool) {
    let data = frame.data.trim();
    if data == "[DONE]" {
        return (None, true);
    }
    let Ok(value) = serde_json::from_str::<Value>(data) else {
        return (None, false);
    };
    if value.get("error").is_some_and(|v| !v.is_null()) {
        return (None, true);
    }
    let text = value["choices"]
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|c| c["delta"]["content"].as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    (text, false)
}
