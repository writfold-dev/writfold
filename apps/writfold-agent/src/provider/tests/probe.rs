//! What a real account's responses say about the prompt cache (#911) and
//! about limits (#879). Never run by a gate: it makes up to 20 requests of about 7,300 tokens with
//! the operator's own sign-in, and is run by hand:
//!
//! ```text
//! cargo test -p writfold-agent --bin writfold-agent -- --ignored --nocapture probe_the_cache
//! ```
//!
//! It prints token counts, header names, event types and error codes. It
//! never prints text, a header's value, a key or an account.
use crate::{auth, provider::plan};
use serde_json::{Value, json};
use std::{collections::BTreeSet, io::Read, time::Duration};

/// One way to build the same conversation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Variant {
    /// As the harness builds it.
    Today,
    /// The instructions first in `input`, no top-level `instructions`.
    DeveloperFirst,
    /// `DeveloperFirst`, with every output item replayed.
    Replayed,
    /// `Today`, with a `prompt_cache_key`.
    Key,
    /// `Today`, with `prompt_cache_options`.
    Options,
}

#[derive(Default)]
struct Seen {
    headers: BTreeSet<String>,
    events: BTreeSet<String>,
}

fn body(variant: Variant, nonce: &str, plan: bool, input: &[Value]) -> Value {
    // Past the 2,048 tokens under which nothing is cached.
    let notes: String = (1..=320)
        .map(|n| {
            format!(
                "Note {n}: item {} of the inventory is kept on shelf {}.\n",
                n * 7,
                n % 13
            )
        })
        .collect();
    let words = format!("[{nonce}] {}\n{notes}", super::super::INSTRUCTIONS);
    let definitions = super::super::tools::definitions();
    let tools = if plan {
        plan::tools(definitions)
    } else {
        definitions
    };
    let mut body = json!({"model": super::super::DEFAULT_MODEL, "tools": tools,
        "parallel_tool_calls": true, "stream": true, "store": false});
    let mut items = input.to_vec();
    match variant {
        Variant::DeveloperFirst | Variant::Replayed => {
            items.insert(0, json!({"role": "developer", "content": words}));
        }
        Variant::Today | Variant::Key | Variant::Options => body["instructions"] = json!(words),
    }
    body["input"] = json!(items);
    if variant == Variant::Key {
        body["prompt_cache_key"] = json!(nonce);
    }
    if variant == Variant::Options {
        body["prompt_cache_options"] = json!({"mode": "implicit"});
    }
    body
}

/// Send one request: its output items, and the row of counts to print.
fn ask(
    source: &auth::Source,
    body: &Value,
    seen: &mut Seen,
) -> Result<(Vec<Value>, String), String> {
    let key = source.resolve()?;
    let sent = ureq::AgentBuilder::new()
        .user_agent(crate::AGENT)
        .timeout(Duration::from_secs(90))
        .redirects(0)
        .build()
        .post(&format!("{}/responses", super::super::DEFAULT_BASE))
        .set("Authorization", &format!("Bearer {}", key.reveal()))
        .set("Content-Type", "application/json")
        .send_string(&body.to_string());
    let (status, response) = match sent {
        Ok(response) => (200, response),
        Err(ureq::Error::Status(code, response)) => (code, response),
        Err(ureq::Error::Transport(why)) => return Err(format!("{:?}", why.kind())),
    };
    for name in response.headers_names() {
        let name = name.to_lowercase();
        let about = ["limit", "usage", "reset", "retry", "codex", "cache"];
        if about.iter().any(|word| name.contains(word)) {
            seen.headers.insert(name);
        }
    }
    let mut text = String::new();
    (response.into_reader().take(8 << 20))
        .read_to_string(&mut text)
        .map_err(|why| format!("{:?}", why.kind()))?;
    if status != 200 {
        let why: Value = serde_json::from_str(&text).unwrap_or_default();
        let part = |name: &str| why["error"][name].as_str().unwrap_or("-").to_owned();
        return Err(format!(
            "status {status} code {} param {}",
            part("code"),
            part("param")
        ));
    }
    let (mut items, mut row) = (Vec::new(), "no usage".to_owned());
    for line in text.lines().filter_map(|line| line.strip_prefix("data: ")) {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let kind = value["type"].as_str().unwrap_or("-");
        seen.events.insert(kind.to_owned());
        if kind == "response.output_item.done" {
            items.push(value["item"].clone());
        }
        if kind == "response.completed" {
            let usage = &value["response"]["usage"];
            let details = &usage["input_tokens_details"];
            row = format!(
                "input {} cached {} written {} output {}",
                usage["input_tokens"],
                details["cached_tokens"],
                details["cache_write_tokens"],
                usage["output_tokens"]
            );
        }
    }
    Ok((items, row))
}

/// The items to send back: all of them, or the calls alone, as today.
fn replay(variant: Variant, plan: bool, items: &[Value]) -> Vec<Value> {
    let mut out = Vec::new();
    for item in items {
        if variant == Variant::Replayed {
            let mut whole = item.clone();
            if let Some(fields) = whole.as_object_mut() {
                fields.remove("status");
            }
            out.push(whole);
        } else if item["type"] == "function_call" {
            let call = json!({"type": "function_call", "call_id": item["call_id"],
                "name": item["name"], "arguments": item["arguments"]});
            out.push(if plan { plan::item(call) } else { call });
        }
    }
    for item in items.iter().filter(|item| item["type"] == "function_call") {
        out.push(
            json!({"type": "function_call_output", "call_id": item["call_id"],
            "output": "the file holds one line: seven"}),
        );
    }
    out
}

#[test]
#[ignore = "asks the provider with the operator's own sign-in"]
fn probe_the_cache() -> Result<(), String> {
    let source = auth::Source::standard(auth::OPENAI, None);
    let plan = source.plan();
    let mut seen = Seen::default();
    println!(
        "route {} · model {}",
        if plan { "plan" } else { "key" },
        super::super::DEFAULT_MODEL
    );
    for variant in [
        Variant::Today,
        Variant::DeveloperFirst,
        Variant::Replayed,
        Variant::Key,
        Variant::Options,
    ] {
        // Its own first words, so that no variant reads another's cache.
        let nonce = format!("probe-{variant:?}-{}", auth::now());
        let mut input = vec![json!({"role": "user",
            "content": "Read notes.txt with the read tool, then say in one word what it holds."})];
        for step in ["first", "same", "tool round", "same"] {
            match ask(&source, &body(variant, &nonce, plan, &input), &mut seen) {
                Err(why) => {
                    println!("{variant:?} · {step} · refused: {why}");
                    break;
                }
                Ok((items, row)) => {
                    let kinds: Vec<_> = items.iter().filter_map(|i| i["type"].as_str()).collect();
                    println!("{variant:?} · {step} · {row} · {}", kinds.join(","));
                    if step == "same" && input.len() == 1 {
                        input.extend(replay(variant, plan, &items));
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    }
    println!("headers {:?}\nevents {:?}", seen.headers, seen.events);
    Ok(())
}
