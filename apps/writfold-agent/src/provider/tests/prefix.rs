//! The start of a request is the request before it (#912): its bytes up to
//! the end of `input` begin the next one's, and what follows (the words,
//! the model, the tools) is the same. Over sessions made from a seed, with
//! calls, text, typed words, a changed model, a resume, a rewind and a cut;
//! it breaks only where the conversation or the model changes.
use super::loopback::{Reply, ok, serve};
use super::*;
use crate::provider::{Endpoint, OpenAi, Secret};
use serde_json::{Value, json};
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

/// A small fixed generator: the same seed, the same session.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) % sides
    }
}

fn frame(value: &Value) -> String {
    format!("data: {value}\n\n")
}

/// The `n`-th response: reasoning, then words or up to two calls or both.
pub(super) fn response(n: usize, words: bool, calls: usize) -> String {
    let done = |item: Value| frame(&json!({"type": "response.output_item.done", "item": item}));
    let mut body = done(
        json!({"type": "reasoning", "id": format!("rs_{n}"), "summary": [],
        "status": "completed", "encrypted_content": format!("opaque-{n}")}),
    );
    if words {
        let said = format!("words {n}");
        body += &frame(&json!({"type": "response.output_text.delta", "delta": said}));
        body += &done(
            json!({"type": "message", "id": format!("msg_{n}"), "role": "assistant",
            "status": "completed", "phase": "commentary",
            "content": [{"type": "output_text", "text": said}]}),
        );
    }
    for k in 0..calls {
        body += &done(
            json!({"type": "function_call", "id": format!("fc_{n}_{k}"), "status": "completed",
            "call_id": format!("call_{n}_{k}"), "name": "read",
            "arguments": "{\"path\":\"src/config.rs\"}"}),
        );
    }
    body + &frame(&json!({"type": "response.completed", "response": {"usage":
        {"input_tokens": 10, "output_tokens": 2, "total_tokens": 12}}}))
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

struct Session {
    base: String,
    model: OpenAi,
    engine: Engine,
    journal: MemoryJournal,
    policy: MockPolicy,
    driver: Driver,
}

impl Session {
    fn model(base: &str, id: &str) -> Result<OpenAi, String> {
        let endpoint = Endpoint::new(base.to_owned(), Secret::new(KEY.into())?);
        Ok(OpenAi::new(endpoint, id.into()))
    }

    fn push(&mut self, events: Vec<Event>) {
        for event in events {
            self.driver.push(event);
        }
        let mut ports = Ports {
            model: &mut self.model,
            policy: &mut self.policy,
            tools: &tools(),
            journal: Some(&mut self.journal),
        };
        self.driver.settle(&mut self.engine, &mut ports, 1_000);
    }

    /// Start again from the journal, as a new process does.
    fn resume(&mut self) -> Result<(), String> {
        let mut model = Self::model(&self.base, "test-model")?;
        let (engine, first) = Engine::new();
        let (engine, _) = replay_in(engine, first, self.journal.events.clone(), &mut model);
        (self.engine, self.model) = (engine, model);
        self.driver = Driver::default();
        Ok(())
    }
}

/// A request's bytes up to the end of its input, and what follows.
pub(super) fn parts(raw: &str) -> Result<(String, String), String> {
    let body = raw.split_once("\r\n\r\n").map_or(raw, |(_, body)| body);
    let at = body.rfind("],\"instructions\":").ok_or("no instructions")?;
    Ok((body[..at].to_owned(), body[at..].to_owned()))
}

fn prompt(text: &str) -> Event {
    Event::Prompt {
        agent: MAIN,
        text: text.into(),
        blocks: Vec::new(),
    }
}

/// What the session did before the request numbered here.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Did {
    Went,
    Resumed,
    /// A model, a rewind or a cut: the start may change here.
    Broke,
}

fn session(seed: u64) -> Result<(usize, usize), String> {
    let mut dice = Dice(seed);
    let replies: Vec<Reply> = (0..80)
        .map(|n| {
            let calls = [0, 0, 1, 1, 2][dice.roll(5) as usize];
            ok(&response(n, calls == 0 || dice.roll(2) == 0, calls))
        })
        .collect();
    let (base, seen) = serve(replies);
    let (engine, _) = Engine::new();
    let mut session = Session {
        model: Session::model(&base, "test-model")?,
        base,
        engine,
        journal: MemoryJournal::default(),
        policy: MockPolicy::default(),
        driver: Driver::default(),
    };
    let sent = || seen.lock().map_or(0, |seen| seen.len());
    let mut before: Vec<Did> = Vec::new();
    let mut since = Did::Went;
    for step in 0..9 {
        let mut events = vec![prompt(&format!("ask {step}"))];
        match dice.roll(8) {
            0 => {
                session.resume()?;
                since = Did::Resumed;
            }
            1 => {
                events.insert(
                    0,
                    Event::Model(ModelChoice {
                        id: format!("model-{step}"),
                        effort: None,
                    }),
                );
                since = Did::Broke;
            }
            2 if step > 1 => {
                events.insert(
                    0,
                    Event::Rewind {
                        agent: MAIN,
                        keep: 1,
                    },
                );
                since = Did::Broke;
            }
            3 if step > 1 => {
                events.insert(0, Event::Compact { asked: None });
                since = Did::Broke;
            }
            4 => events.push(prompt("typed while it works")),
            _ => {}
        }
        session.push(events);
        while before.len() < sent() {
            before.push(since);
            since = Did::Went;
        }
    }
    compare(&seen.lock().map_err(|e| e.to_string())?, &before)
}

/// Each pair of neighbouring requests: how many were held to the property,
/// and how many of those spanned a resume.
fn compare(seen: &[String], before: &[Did]) -> Result<(usize, usize), String> {
    let (mut held, mut resumed) = (0, 0);
    let mut last: Option<(String, String)> = None;
    for (n, (raw, did)) in seen.iter().zip(before).enumerate() {
        // A summary's request is its own and no part of the conversation.
        if !raw.contains("\"tools\"") {
            continue;
        }
        let now = parts(raw)?;
        if let Some((start, rest)) = &last
            && *did != Did::Broke
        {
            if !now.0.starts_with(start.as_str()) {
                return Err(format!(
                    "request {n} ({did:?}) does not start as the one before:\n{start}\n{}",
                    now.0
                ));
            }
            if *rest != now.1 {
                return Err(format!("request {n}: what follows the input changed"));
            }
            held += 1;
            resumed += usize::from(*did == Did::Resumed);
        }
        last = Some(now);
    }
    Ok((held, resumed))
}

#[test]
fn a_request_starts_with_the_one_before_it() -> TestResult {
    let (mut held, mut resumed) = (0, 0);
    for seed in 0..60 {
        let (one, two) = session(seed).map_err(|why| format!("seed {seed}: {why}"))?;
        (held, resumed) = (held + one, resumed + two);
    }
    assert!(held > 300 && resumed > 20, "{held} {resumed}");
    Ok(())
}
