//! The wire forms of a request and its stream, behind the one [`super::Model`]
//! port. What is common is here: a finished answer, or why there is none. An
//! answer is finished only when its stream said so; the engine's steps are
//! made from a [`Reply`] alike for every form.
use super::sse::{Frame, Sse};
use crate::providers::wire::Wire;
use serde_json::Value;
use writfold_harness::event::Used;

pub mod chat;
pub mod responses;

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
    /// In the order the model wrote them.
    pub calls: Vec<Called>,
    pub used: Used,
    /// What is sent back to the provider as it came (#912).
    pub items: Vec<String>,
}

/// A response that did not: what it said before, and why it ended.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Cut {
    pub text: String,
    pub reason: String,
}

/// What a response's bytes say.
pub struct Read {
    pub reply: Result<Reply, Cut>,
    /// The counts of a response that arrived, for the record of use.
    pub arrived: Option<Used>,
    /// The event that ended it, for the reader of limits.
    pub last: Option<Value>,
}

/// Read a whole body; `cut` is why it stops short of its clean end, if so.
pub fn read(wire: Wire, body: &[u8], cut: Option<&str>) -> Read {
    let mut parser = Sse::default();
    let frames = parser.feed(body);
    let cut = (cut.map(str::to_owned))
        .or_else(|| (parser.unfinished()).then(|| "the stream stopped inside a frame".to_owned()));
    match wire {
        Wire::Responses => responses::read(&frames, cut),
        Wire::Chat(facts) => chat::read(facts, &frames, cut),
    }
}

/// The words a frame adds to the reply, and whether nothing after it is read.
pub fn words(wire: Wire, frame: &Frame) -> (Option<String>, bool) {
    match wire {
        Wire::Responses => responses::words(frame),
        Wire::Chat(_) => chat::words(frame),
    }
}

/// What a request names.
pub struct Ask<'a> {
    pub model: &'a str,
    pub effort: Option<&'a str>,
    pub instructions: &'a str,
}

/// Why `effort` cannot be asked of `model`; the Responses API says so itself.
pub fn unfit(wire: Wire, model: &str, effort: Option<&str>) -> Option<String> {
    let (Wire::Chat(facts), Some(effort)) = (wire, effort) else {
        return None;
    };
    let takes = facts.efforts(model);
    (!takes.contains(&effort)).then(|| match takes {
        [] => format!("{model} takes no effort setting, so `{effort}` was not sent"),
        _ => format!(
            "{model} does not take effort `{effort}`; it takes {}",
            takes.join(", ")
        ),
    })
}
