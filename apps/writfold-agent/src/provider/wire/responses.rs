//! The provider's response stream, read frame by frame into one reply.
//! Events are matched by their `type` and unknown types are ignored, so a
//! new event does not break a turn. Nothing leaves this reader until the
//! stream ended in a terminal event: a call is complete only at its
//! `output_item.done`, and a stream that stops anywhere else is a failure
//! that keeps its text and drops every call.
use super::super::{INSTRUCTIONS, OpenAi, history::Item, plan, sse::Frame, tools};
use serde_json::{Value, json};
use writfold_harness::{event::Used, id::AgentId};

/// One complete function call.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Called {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

/// A response that completed.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Reply {
    pub text: String,
    pub calls: Vec<Called>,
    pub used: Used,
    /// Every output item, in order, as it is sent back (#912): the
    /// provider's JSON without `status`.
    pub items: Vec<String>,
}

/// A response that did not: what it said before, and why it ended.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Cut {
    pub text: String,
    pub reason: String,
}

#[derive(Debug, Default)]
pub struct Reader {
    arrived: Option<Used>,
    /// The terminal event as it came, for the reader of limits.
    last: Option<Value>,
    reply: Reply,
    /// Calls started and not yet done, by output index.
    open: Vec<usize>,
    end: Option<Result<(), String>>,
}

/// The counts of a response's `usage`; what it does not say is absent.
fn used(usage: &Value) -> Used {
    let (input, output) = (
        usage["input_tokens"].as_u64(),
        usage["output_tokens"].as_u64(),
    );
    let parts = || Some(input?.saturating_add(output?));
    Used {
        total: usage["total_tokens"].as_u64().or_else(parts),
        input,
        cached: usage["input_tokens_details"]["cached_tokens"].as_u64(),
        written: usage["input_tokens_details"]["cache_write_tokens"].as_u64(),
        output,
        after: None,
    }
}

fn message(value: &Value) -> String {
    let code = value["code"].as_str().or(value["error"]["code"].as_str());
    if let Some(advice) = code.and_then(plan::advice) {
        return advice;
    }
    let said = value["message"]
        .as_str()
        .or(value["error"]["message"].as_str());
    said.unwrap_or("no message").chars().take(300).collect()
}

impl Reader {
    /// Read one frame. Frames after the terminal event are ignored.
    pub fn frame(&mut self, frame: &Frame) {
        if self.end.is_some() {
            return;
        }
        let Ok(value) = serde_json::from_str::<Value>(&frame.data) else {
            // Not JSON (a `[DONE]` marker of a compatible endpoint): nothing to read.
            return;
        };
        let index = value["output_index"].as_u64().map(|n| n as usize);
        match value["type"].as_str().unwrap_or(&frame.event) {
            "response.output_text.delta" | "response.refusal.delta" => {
                self.reply
                    .text
                    .push_str(value["delta"].as_str().unwrap_or(""));
            }
            "response.output_item.added" if value["item"]["type"] == "function_call" => {
                self.open.extend(index);
            }
            "response.output_item.done" => {
                let mut item = value["item"].clone();
                if let Some(fields) = item.as_object_mut() {
                    fields.remove("status");
                    self.reply.items.push(item.to_string());
                }
                if value["item"]["type"] == "function_call" {
                    self.done(index, &value["item"]);
                }
            }
            "response.completed" => {
                self.last = Some(value.clone());
                self.reply.used = used(&value["response"]["usage"]);
                self.arrived = Some(self.reply.used);
                self.end = Some(if self.open.is_empty() {
                    Ok(())
                } else {
                    Err("a tool call never finished".into())
                });
            }
            "response.incomplete" => {
                self.spent(&value["response"]["usage"]);
                let why = value["response"]["incomplete_details"]["reason"].as_str();
                let why = format!("the response was cut off ({})", why.unwrap_or("no reason"));
                self.end = Some(Err(why));
            }
            "response.failed" => {
                self.spent(&value["response"]["usage"]);
                let why = message(&value["response"]["error"]);
                self.end = Some(Err(format!("the provider failed the response: {why}")));
            }
            "error" => {
                self.end = Some(Err(format!(
                    "the provider sent an error: {}",
                    message(&value)
                )));
            }
            _ => {}
        }
    }

    /// A response that did not complete and says what it spent.
    fn spent(&mut self, usage: &Value) {
        if usage.is_object() {
            self.arrived = Some(used(usage));
        }
    }

    /// What the response that arrived reported, for the record of use:
    /// nothing while none has, or where the stream was cut.
    pub fn arrived(&self) -> Option<Used> {
        self.arrived
    }

    /// The event that ended a completed response.
    pub fn last(&self) -> Option<&Value> {
        self.last.as_ref()
    }

    fn done(&mut self, index: Option<usize>, item: &Value) {
        if let Some(index) = index {
            self.open.retain(|open| *open != index);
        }
        let field = |key: &str| item[key].as_str().unwrap_or("").to_owned();
        self.reply.calls.push(Called {
            id: field("call_id"),
            name: field("name"),
            arguments: field("arguments"),
        });
    }

    /// The stream ended (`cut`: the connection or the frame was cut).
    pub fn finish(self, cut: Option<String>) -> Result<Reply, Cut> {
        let text = self.reply.text.clone();
        match (self.end, cut) {
            // Completed: a connection that drops afterwards changes nothing.
            (Some(Ok(())), _) => Ok(self.reply),
            (Some(Err(reason)), _) | (None, Some(reason)) => Err(Cut { text, reason }),
            (None, None) => Err(Cut {
                text,
                reason: "the stream ended before the response completed".into(),
            }),
        }
    }
}

/// The words a frame adds to the reply, if it is a text frame; and whether
/// it is a frame after which nothing is read. The live view takes its
/// words from here, so what it paints is what [`Reader`] keeps.
pub fn words(frame: &Frame) -> (Option<String>, bool) {
    let Ok(value) = serde_json::from_str::<Value>(&frame.data) else {
        return (None, false);
    };
    match value["type"].as_str().unwrap_or(&frame.event) {
        "response.output_text.delta" | "response.refusal.delta" => {
            (value["delta"].as_str().map(str::to_owned), false)
        }
        "response.completed" | "response.incomplete" | "response.failed" | "error" => (None, true),
        _ => (None, false),
    }
}

impl OpenAi {
    /// The request body for `agent`'s conversation as it stands.
    pub fn body(&self, agent: AgentId) -> String {
        let brief = (self.brief.iter()).map(|row| json!({"role": "developer", "content": row}));
        let input: Vec<Value> = brief
            .chain(self.history.wire(agent))
            .map(|wire| if self.plan { plan::item(wire) } else { wire })
            .collect();
        let tools = tools::offered(&self.withheld);
        let tools = if self.plan { plan::tools(tools) } else { tools };
        let (model, effort) = self.named(agent);
        let mut body = json!({"model": model, "instructions": INSTRUCTIONS, "input": input,
               "tools": tools, "parallel_tool_calls": true,
               "stream": true, "store": false});
        if let Some(effort) = effort {
            body["reasoning"] = json!({"effort": effort});
        }
        body.to_string()
    }
}

impl Item {
    pub fn wire(&self) -> Value {
        match self {
            Item::Prompt(text) | Item::User(text) | Item::Left(text) => {
                json!({"role": "user", "content": text})
            }
            Item::Start(rows, at) => {
                let (source, text) = rows.get(*at).cloned().unwrap_or_default();
                json!({"role": "user", "content": format!("[{source}] {text}")})
            }
            Item::Said(text) => json!({"type": "message", "role": "assistant",
                "content": [{"type": "output_text", "text": text}]}),
            Item::Call {
                id,
                name,
                arguments,
            } => json!({"type": "function_call", "call_id": id, "name": name,
                        "arguments": arguments}),
            Item::Output { id, text } => {
                json!({"type": "function_call_output", "call_id": id, "output": text})
            }
        }
    }
}
