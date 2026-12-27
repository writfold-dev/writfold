//! When the operator is shown that a call ended (#1171): as it ends, not as
//! it is released to the model.
use super::batch::{ok, released, started, waits, want};
use super::children::pass;
use crate::engine::Engine;
use crate::event::{Command, Event, Released, View};
use crate::id::{AgentId, CallId};
use crate::tool::Kind;

/// The calls whose end `commands` shows the operator.
fn shown_ended(commands: &[Command]) -> Vec<CallId> {
    (commands.iter())
        .filter_map(|command| match command {
            Command::Show(View::CallFinished { call, .. }) => Some(*call),
            _ => None,
        })
        .collect()
}

/// End the child and its parent's spawn call: everything that came of it.
fn child_ends(engine: &mut Engine, kid: AgentId) -> Vec<Command> {
    engine.step(Event::ModelText {
        agent: kid,
        text: "report".to_owned(),
    });
    let done = engine.step(Event::ModelDone { agent: kid });
    let mut out = Vec::new();
    for (agent, site, wait, call) in waits(&done) {
        let ended = engine.step(pass(agent, site, wait, call));
        for (agent, site, wait, call) in waits(&ended) {
            out.extend(engine.step(pass(agent, site, wait, call)));
        }
        out.extend(ended);
    }
    out
}

/// A step's calls are released in the order written; each one's end is
/// shown when it ends (#1171).
#[test]
fn each_childs_call_is_shown_ended_when_it_reports_not_when_it_is_released() {
    let mut engine = started();
    let main = AgentId::MAIN;
    let asked = engine.step(Event::ModelCalls {
        agent: main,
        calls: ["first", "second", "third"]
            .map(|task| want("spawn", Kind::Spawn, task))
            .into(),
    });
    let mut kids = Vec::new();
    for (_, site, wait, call) in waits(&asked) {
        let started = engine.step(pass(main, site, wait, call));
        for (kid, site, wait, call) in waits(&started) {
            engine.step(pass(kid, site, wait, call));
            kids.push(kid);
        }
    }
    let mut ends = Vec::new();
    let mut last = Vec::new();
    for n in [2, 0, 1] {
        let Some(kid) = kids.get(n) else { continue };
        last = child_ends(&mut engine, *kid);
        ends.push(shown_ended(&last));
    }
    assert_eq!(ends, [[CallId(3)], [CallId(1)], [CallId(2)]]);
    let calls: Vec<CallId> = (released(&last).into_iter().flatten())
        .filter_map(|row| match row {
            Released::Result { call, .. } => Some(*call),
            _ => None,
        })
        .collect();
    assert_eq!(calls, [CallId(1), CallId(2), CallId(3)]);
}

/// A result its record site does not pass is withheld from the screen too.
#[test]
fn a_result_that_waits_and_was_not_recorded_is_not_shown_as_ended() {
    let mut engine = started();
    let main = AgentId::MAIN;
    let asked = engine.step(Event::ModelCalls {
        agent: main,
        calls: vec![
            want("read", Kind::Read, "a.rs"),
            want("read", Kind::Read, "b.rs"),
        ],
    });
    for (_, site, wait, call) in waits(&asked) {
        engine.step(pass(main, site, wait, call));
    }
    let back = engine.step(Event::ToolReturned {
        call: CallId(2),
        outcome: ok("b"),
    });
    assert!(shown_ended(&back).is_empty(), "not recorded yet: {back:?}");
    let (_, site, wait, call) = waits(&back)[0];
    let mut judged = pass(main, site, wait, call);
    if let Event::Verdict { verdict, .. } = &mut judged {
        verdict.decision = writfold_core::guard::Decision::Deny.into();
    }
    let out = engine.step(judged);
    // The turn is held and the running call is cut; the withheld one says
    // nothing of its result.
    assert!(!shown_ended(&out).contains(&CallId(2)), "{out:?}");
}
