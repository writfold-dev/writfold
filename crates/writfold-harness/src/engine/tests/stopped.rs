//! A call stopped while it ran (#467, #972): uncertain only when it could
//! have changed something.
use super::{answer, asked, prompted};
use crate::engine::{Engine, STOPPED_READ, UNCERTAIN};
use crate::event::{Command, Event, View};
use crate::id::{AgentId, CallId};
use crate::site::{Site, Verdict};
use crate::tool::Kind;

/// The trailers shown when the main agent's `run` call with `args` is
/// interrupted while it runs.
fn stopped_trailers(args: &str) -> Vec<String> {
    let (mut engine, _) = Engine::new();
    let main = AgentId::MAIN;
    if let Some(opening) = prompted(&mut engine) {
        engine.step(answer(Site::PromptSubmit, opening, Verdict::pass()));
    }
    let judged = asked(&engine.step(Event::ModelCall {
        agent: main,
        tool: "run".into(),
        kind: Kind::Shell,
        subject: "cargo test".into(),
        args: args.to_owned(),
    }));
    if let Some(judged) = judged {
        engine.step(Event::Verdict {
            agent: main,
            site: Site::PreTool,
            consult: judged,
            call: Some(CallId(1)),
            verdict: Verdict::pass(),
        });
    }
    (engine.step(Event::Interrupt { agent: main }))
        .into_iter()
        .filter_map(|command| match command {
            Command::Show(View::CallFinished { trailer, .. }) => Some(trailer),
            _ => None,
        })
        .collect()
}

#[test]
fn an_interrupted_running_call_is_reported_uncertain() {
    assert_eq!(stopped_trailers(r#"{"write":true}"#), [UNCERTAIN]);
}

/// A call that could not write is not uncertain (#972).
#[test]
fn an_interrupted_read_only_call_only_lost_its_output() {
    assert_eq!(stopped_trailers(""), [STOPPED_READ]);
    assert_eq!(stopped_trailers(r#"{"read":["/x"]}"#), [STOPPED_READ]);
}
