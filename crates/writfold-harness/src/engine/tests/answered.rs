//! The law of what a request holds: every call a step asked for is answered
//! exactly once, in the order asked, on every way out of the step. A
//! provider refuses a request that holds a call with no answer.
use super::batch::{ok, started, waits, want};
use super::children::pass;
use super::{must, prompted};
use crate::engine::Engine;
use crate::event::{Command, Event, Released};
use crate::id::{AgentId, CallId};
use crate::site::{Site, Verdict};
use crate::tool::Kind;

const MAIN: AgentId = AgentId::MAIN;

fn reads(engine: &mut Engine, count: usize) -> Vec<Command> {
    let calls = (0..count)
        .map(|n| want("read", Kind::Read, &format!("{n}.rs")))
        .collect();
    engine.step(Event::ModelCalls { agent: MAIN, calls })
}

/// Pass every site `out` waits on for `agent`, and what that asks.
fn passing(engine: &mut Engine, out: &[Command]) -> Vec<Command> {
    let mut all = Vec::new();
    for (agent, site, consult, call) in waits(out) {
        all.extend(engine.step(pass(agent, site, consult, call)));
    }
    all
}

/// Return the call and pass the site that records it.
fn returned(engine: &mut Engine, call: u64) -> Vec<Command> {
    let back = engine.step(Event::ToolReturned {
        call: CallId(call),
        outcome: ok("x"),
    });
    passing(engine, &back)
}

/// The next prompt of the operator, up to its request.
fn next_prompt(engine: &mut Engine) -> Vec<Command> {
    let opening = must(prompted(engine), "the prompt was not judged");
    engine.step(pass(MAIN, Site::PromptSubmit, opening, None))
}

/// The answers the requests among `outs` carry to the main agent.
fn answers(outs: &[&[Command]]) -> Vec<u64> {
    (outs.iter().flat_map(|out| out.iter()))
        .filter_map(|command| match command {
            Command::Request { agent, released } if *agent == MAIN => Some(released),
            _ => None,
        })
        .flatten()
        .filter_map(|row| match row {
            Released::Result { call, .. }
            | Released::Refusal { call, .. }
            | Released::Interrupted { call } => Some(call.0),
            _ => None,
        })
        .collect()
}

#[test]
fn a_step_over_the_limit_answers_each_of_its_calls() {
    for count in [33, 40] {
        let mut engine = started();
        let out = reads(&mut engine, count);
        let expected: Vec<u64> = (1..=count as u64).collect();
        assert_eq!(answers(&[&out]), expected, "{out:?}");
        let said = format!("{out:?}");
        assert!(said.contains("at most 32 are allowed and none was run"));
    }
}

/// Stopped with no call judged, with calls running, and with a later call
/// answered and waiting behind an earlier one.
#[test]
fn a_stopped_step_answers_each_of_its_calls_however_far_they_got() {
    for stage in 0..4 {
        let mut engine = started();
        let asked = reads(&mut engine, 3);
        if stage > 0 {
            passing(&mut engine, &asked);
        }
        if stage > 1 {
            returned(&mut engine, 2);
        }
        if stage > 2 {
            returned(&mut engine, 1);
        }
        let stopped = engine.step(Event::Interrupt { agent: MAIN });
        let next = next_prompt(&mut engine);
        assert_eq!(answers(&[&stopped, &next]), [1, 2, 3], "stage {stage}");
    }
}

#[test]
fn a_step_stopped_with_a_child_answers_the_spawn_and_the_rest() {
    let mut engine = started();
    let asked = engine.step(Event::ModelCalls {
        agent: MAIN,
        calls: vec![
            want("spawn", Kind::Spawn, "worker"),
            want("read", Kind::Read, "a.rs"),
        ],
    });
    passing(&mut engine, &asked);
    let stopped = engine.step(Event::Interrupt { agent: MAIN });
    let next = next_prompt(&mut engine);
    assert_eq!(answers(&[&stopped, &next]), [1, 2]);
}

/// The step ended, its results waited behind the judging of the operator's
/// words, and the operator stopped then: the results are not lost.
#[test]
fn a_held_request_that_is_dropped_keeps_its_answers() {
    let mut engine = started();
    let asked = reads(&mut engine, 1);
    passing(&mut engine, &asked);
    let sent = engine.step(Event::OperatorMail {
        from: crate::bus::Sender::Operator,
        id: None,
        to: MAIN,
        text: "also b.rs".into(),
    });
    passing(&mut engine, &sent);
    let held = returned(&mut engine, 1);
    assert_eq!(answers(&[&held]), [0_u64; 0], "{held:?}");
    let stopped = engine.step(Event::Interrupt { agent: MAIN });
    let next = next_prompt(&mut engine);
    assert_eq!(answers(&[&stopped, &next]), [1]);
}

/// A resume applies the journal's events to a new engine and closes what
/// they left open. A step over the limit in an old journal is answered too.
#[test]
fn a_resumed_session_holds_each_answer_once() {
    for count in [2, 33] {
        let mut engine = started();
        let mut outs = vec![reads(&mut engine, count)];
        if count == 2 {
            let ran = passing(&mut engine, &outs[0]);
            outs.push(ran);
        }
        for event in crate::replay::close(&engine) {
            outs.push(engine.step(event));
        }
        if count > 32 {
            outs.push(engine.step(Event::Interrupt { agent: MAIN }));
        }
        outs.push(next_prompt(&mut engine));
        let outs: Vec<&[Command]> = outs.iter().map(Vec::as_slice).collect();
        let expected: Vec<u64> = (1..=count as u64).collect();
        assert_eq!(answers(&outs), expected);
    }
}

/// A site that refuses one call of a step still answers each once.
#[test]
fn a_refused_call_is_answered_once() {
    let mut engine = started();
    let asked = reads(&mut engine, 2);
    let (agent, site, consult, call) = waits(&asked)[0];
    let refused = engine.step(Event::Verdict {
        agent,
        site,
        consult,
        call,
        verdict: Verdict::expired(site),
    });
    let rest = engine.step(pass(
        MAIN,
        waits(&asked)[1].1,
        waits(&asked)[1].2,
        waits(&asked)[1].3,
    ));
    let done = returned(&mut engine, 2);
    assert_eq!(answers(&[&refused, &rest, &done]), [1, 2]);
}
