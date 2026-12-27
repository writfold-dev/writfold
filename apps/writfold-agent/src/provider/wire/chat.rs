//! Chat Completions with a stream (#1121): the whole conversation as
//! messages, the answer as `chat.completion.chunk`s to `[DONE]`. A call
//! comes in pieces under its index and is one only when the answer finished
//! with `tool_calls`; any other end is a failure that keeps the text and
//! drops every call. An error object inside the stream is such an end.
use super::super::{history::Item, history::Piece, sse::Frame};
use super::{Ask, Called, Cut, Read, Reply};
use crate::providers::wire::Chat;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use writfold_harness::event::Used;

/// The body of a request. `tools` are as [`super::super::tools`] declares
/// them; `brief` is the row every conversation starts with.
pub fn body(
    facts: &Chat,
    ask: &Ask<'_>,
    brief: Option<&str>,
    pieces: Vec<Piece<'_>>,
    tools: Vec<Value>,
) -> Result<Value, String> {
    let system = |text: &str| json!({"role": "system", "content": text});
    let mut said = vec![system(ask.instructions)];
    said.extend(brief.map(system));
    said.extend(messages(pieces));
    let mut body = request(facts, ask, said)?;
    if !tools.is_empty() {
        body["tools"] = tools.into_iter().map(tool).collect();
    }
    Ok(body)
}

/// A request of `messages`, with no tools; an error, and no request, when it
/// asks an effort its model is not documented to take.
pub fn request(facts: &Chat, ask: &Ask<'_>, messages: Vec<Value>) -> Result<Value, String> {
    let takes = facts.efforts(ask.model);
    if let Some(effort) = ask.effort.filter(|effort| !takes.contains(effort)) {
        let model = ask.model;
        return Err(match takes {
            [] => format!("{model} takes no effort setting, so `{effort}` was not sent"),
            _ => format!(
                "{model} does not take effort `{effort}`; it takes {}",
                takes.join(", ")
            ),
        });
    }
    let mut body = json!({"model": ask.model, "messages": messages, "stream": true});
    if facts.asks_usage {
        body["stream_options"] = json!({"include_usage": true});
    }
    if facts.asks_tool_stream {
        body["tool_stream"] = json!(true);
    }
    if facts.asks_kept_thinking {
        body["thinking"] = json!({"type": "enabled", "clear_thinking": false});
    }
    if let Some(effort) = ask.effort {
        body["reasoning_effort"] = json!(effort);
    }
    Ok(body)
}

/// A tool in this form: its declaration under `function`.
fn tool(mut declared: Value) -> Value {
    if let Some(fields) = declared.as_object_mut() {
        fields.remove("type");
        fields.remove("strict");
    }
    json!({"type": "function", "function": declared})
}

fn call(id: &str, name: &str, arguments: &str) -> Value {
    json!({"id": id, "type": "function",
           "function": {"name": name, "arguments": arguments}})
}

/// The messages of a conversation. Every call of an assistant message is
/// answered by one `tool` message directly after it, in the calls' order: a
/// note or mail that arrived between two results follows the last of them.
#[derive(Default)]
struct Messages {
    done: Vec<Value>,
    /// Our own record of an assistant message that is still being gathered.
    open: Option<(String, Vec<Value>)>,
    /// Calls of the last assistant message with no result yet.
    waiting: usize,
    held: Vec<Value>,
}

impl Messages {
    fn close(&mut self) {
        let Some((content, calls)) = self.open.take() else {
            return;
        };
        let mut message = json!({"role": "assistant", "content": content});
        self.waiting = calls.len();
        if !calls.is_empty() {
            message["tool_calls"] = calls.into();
        }
        self.done.push(message);
    }

    fn take(&mut self, item: &Item) {
        match item {
            Item::Said(text) => {
                self.close();
                self.open = Some((text.clone(), Vec::new()));
            }
            Item::Call {
                id,
                name,
                arguments,
            } => {
                let open = self.open.get_or_insert_default();
                open.1.push(call(id, name, arguments));
            }
            Item::Output { id, text } => {
                self.close();
                (self.done).push(json!({"role": "tool", "tool_call_id": id, "content": text}));
                self.waiting = self.waiting.saturating_sub(1);
                if self.waiting == 0 {
                    self.done.append(&mut self.held);
                }
            }
            Item::Prompt(text) | Item::User(text) | Item::Left(text) => self.user(text),
            Item::Start(rows, at) => {
                let (source, text) = rows.get(*at).cloned().unwrap_or_default();
                self.user(&format!("[{source}] {text}"));
            }
        }
    }

    fn user(&mut self, text: &str) {
        self.close();
        let message = json!({"role": "user", "content": text});
        match self.waiting {
            0 => self.done.push(message),
            _ => self.held.push(message),
        }
    }
}

pub fn messages(pieces: Vec<Piece<'_>>) -> Vec<Value> {
    let mut all = Messages::default();
    for piece in pieces {
        match piece {
            Piece::Item(item) => all.take(item),
            // The assistant message as it came.
            Piece::Kept(kept) => {
                all.close();
                for message in kept.wire() {
                    all.waiting = message["tool_calls"].as_array().map_or(0, Vec::len);
                    all.done.push(message);
                }
            }
        }
    }
    all.close();
    all.done.append(&mut all.held);
    all.done
}

/// The counts of a `usage` object; what it does not say is absent.
fn used(usage: &Value) -> Used {
    let (input, output) = (
        usage["prompt_tokens"].as_u64(),
        usage["completion_tokens"].as_u64(),
    );
    let parts = || Some(input?.saturating_add(output?));
    let details = &usage["prompt_tokens_details"];
    Used {
        total: usage["total_tokens"].as_u64().or_else(parts),
        input,
        cached: (details["cached_tokens"].as_u64()).or(usage["cached_tokens"].as_u64()),
        written: details["cache_write_tokens"].as_u64(),
        output,
        after: None,
    }
}

/// One chunk's parts that are read: the first choice's delta and finish, the
/// counts, and an error.
struct Chunk(Value);

impl Chunk {
    /// None for data that is not a JSON object.
    fn of(frame: &Frame) -> Option<Self> {
        let data: Value = serde_json::from_str(&frame.data).ok()?;
        data.is_object().then_some(Chunk(data))
    }

    fn choice(&self) -> Option<&Value> {
        (self.0["choices"].as_array()?.iter())
            .find(|choice| choice["index"].as_u64().is_none_or(|index| index == 0))
    }

    fn text(&self) -> Option<&str> {
        self.choice()?["delta"]["content"].as_str()
    }

    fn finish(&self) -> Option<&str> {
        self.choice()?["finish_reason"].as_str()
    }

    /// The provider's own words for an error sent inside the stream.
    fn error(&self) -> Option<String> {
        let error = self.0.get("error").filter(|error| !error.is_null())?;
        let said = error["message"].as_str().or(error.as_str());
        let said: String = said.unwrap_or("no message").chars().take(300).collect();
        let code = match &error["code"] {
            Value::Number(code) => Some(code.to_string()),
            code => code.as_str().map(str::to_owned),
        };
        let code = code.map_or_else(String::new, |code| format!(" ({code})"));
        Some(format!("the provider sent an error: {said}{code}"))
    }
}

/// See [`super::words`].
pub fn words(frame: &Frame) -> (Option<String>, bool) {
    let Some(chunk) = Chunk::of(frame) else {
        // `[DONE]`, or a chunk that cannot be read: nothing after it counts.
        return (None, true);
    };
    if chunk.error().is_some() {
        return (None, true);
    }
    (chunk.text().map(str::to_owned), chunk.finish().is_some())
}

/// Whether an answer that finished for `reason` with these calls is whole: a
/// call has an ID and a name, no two share an ID, and calls come with
/// `tool_calls` and with nothing else.
fn whole(reason: &str, calls: &[Called]) -> Result<(), String> {
    match reason {
        "tool_calls" if calls.is_empty() => {
            return Err("the response ended for tool calls and made none".to_owned());
        }
        "tool_calls" => {}
        "stop" if calls.is_empty() => {}
        "stop" => return Err("the response made tool calls and ended with `stop`".to_owned()),
        "length" => return Err("the response was cut off (length)".to_owned()),
        other => {
            let other: String = other.chars().take(100).collect();
            return Err(format!("the provider ended the response: {other}"));
        }
    }
    let mut ids = BTreeSet::new();
    for one in calls {
        if one.id.is_empty() {
            return Err("a tool call came without an ID".to_owned());
        }
        if one.name.is_empty() {
            return Err("a tool call came without a name".to_owned());
        }
        if !ids.insert(&one.id) {
            return Err("two tool calls came with one ID".to_owned());
        }
    }
    Ok(())
}

#[derive(Default)]
struct Reader {
    text: String,
    reasoning: String,
    calls: BTreeMap<u64, Called>,
    used: Used,
    arrived: Option<Used>,
    /// The finish reason, or what ended the stream without one.
    end: Option<Result<String, String>>,
}

impl Reader {
    /// A frame that is no chunk. `[DONE]` closes the stream; anything else
    /// may have held words or a piece of a call, so an answer that had not
    /// finished cannot be whole.
    fn other(&mut self, data: &str) {
        if data != "[DONE]" && self.end.is_none() {
            self.end = Some(Err("a chunk of the stream could not be read".to_owned()));
        }
    }

    fn chunk(&mut self, chunk: &Chunk) {
        // The counts may follow the end, in a chunk of their own.
        if chunk.0["usage"].is_object() {
            self.used = used(&chunk.0["usage"]);
            self.arrived = Some(self.used);
        }
        if self.end.is_some() {
            return;
        }
        if let Some(why) = chunk.error() {
            self.end = Some(Err(why));
            return;
        }
        self.text.push_str(chunk.text().unwrap_or(""));
        let Some(choice) = chunk.choice() else {
            return;
        };
        let delta = &choice["delta"];
        self.reasoning
            .push_str(delta["reasoning_content"].as_str().unwrap_or(""));
        for part in delta["tool_calls"].as_array().into_iter().flatten() {
            if let Err(why) = self.piece(part) {
                self.end = Some(Err(why));
                return;
            }
        }
        if let Some(reason) = chunk.finish() {
            self.end = Some(Ok(reason.to_owned()));
        }
    }

    /// A piece of a call: under its index, or, with none, the last call's
    /// unless it brings another ID.
    fn piece(&mut self, part: &Value) -> Result<(), String> {
        let id = part["id"].as_str().unwrap_or("");
        let at = part["index"].as_u64().unwrap_or_else(|| {
            let last = self.calls.last_key_value();
            last.map_or(0, |(at, call)| {
                let another = !id.is_empty() && !call.id.is_empty() && call.id != id;
                at.saturating_add(u64::from(another))
            })
        });
        let call = self.calls.entry(at).or_insert_with(|| Called {
            id: String::new(),
            name: String::new(),
            arguments: String::new(),
        });
        if !id.is_empty() {
            if !call.id.is_empty() && call.id != id {
                return Err("two tool calls came under one index".to_owned());
            }
            id.clone_into(&mut call.id);
        }
        let function = &part["function"];
        if call.name.is_empty() {
            call.name.push_str(function["name"].as_str().unwrap_or(""));
        }
        call.arguments
            .push_str(function["arguments"].as_str().unwrap_or(""));
        Ok(())
    }

    fn finish(self, facts: &Chat, cut: Option<String>) -> Read {
        let calls: Vec<Called> = self.calls.into_values().collect();
        let end = match (self.end, cut) {
            // Finished: a connection that drops afterwards changes nothing.
            (Some(Ok(reason)), _) => whole(&reason, &calls),
            (Some(Err(why)), _) | (None, Some(why)) => Err(why),
            (None, None) => Err("the stream ended before the response completed".to_owned()),
        };
        let text = self.text;
        let reply = match end {
            Err(reason) => Err(Cut { text, reason }),
            Ok(()) => {
                let mut items = Vec::new();
                if facts.returns_reasoning && !self.reasoning.is_empty() {
                    let mut message = json!({"role": "assistant", "content": text,
                        "reasoning_content": self.reasoning});
                    if !calls.is_empty() {
                        message["tool_calls"] = (calls.iter())
                            .map(|one| call(&one.id, &one.name, &one.arguments))
                            .collect();
                    }
                    items.push(message.to_string());
                }
                Ok(Reply {
                    text,
                    calls,
                    used: self.used,
                    items,
                })
            }
        };
        // A finished response arrived, whether or not it said what it spent.
        let arrived = self.arrived.or(reply.is_ok().then(Used::default));
        Read {
            reply,
            arrived,
            last: None,
        }
    }
}

pub fn read(facts: &Chat, frames: &[Frame], cut: Option<String>) -> Read {
    let mut reader = Reader::default();
    for frame in frames {
        match Chunk::of(frame) {
            Some(chunk) => reader.chunk(&chunk),
            None => reader.other(&frame.data),
        }
    }
    reader.finish(facts, cut)
}
