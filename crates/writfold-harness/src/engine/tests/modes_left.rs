//! A call that has not started is judged again in the mode it starts in.
use super::batch::waits;
use super::modes::{asked, asking, judged, network, opened, permit, ran, removes, wanted};
use crate::engine::Engine;
use crate::engine::Permit;
use crate::event::Answer;
use crate::event::{Command, Event, Mode, View, Wanted};
use crate::id::AgentId;
use crate::id::RequestId;
use crate::site::Verdict;
use crate::standings::Standings;
use crate::standings::Words;
use crate::tool::Allowed;
use crate::tool::Kind;
use writfold_core::guard::Decision;
/// Answer every site with a pass, those that follow too.
fn passed(engine: &mut Engine, mut all: Vec<Command>) -> Vec<Command> {
    let mut at = 0;
    while at < all.len() {
        for (agent, site, consult, call) in waits(&all[at..=at]) {
            all.extend(engine.step(Event::Verdict {
                agent,
                site,
                consult,
                call,
                verdict: Verdict::pass(),
            }));
        }
        at += 1;
    }
    all
}

/// What a dispatched call makes of its start after the operator left open.
fn left_open(engine: &mut Engine, call: Wanted) -> Option<Result<Allowed, String>> {
    let out = judged(engine, call, Verdict::pass());
    let permit = permit(&out)?;
    engine.step(Event::Mode(Mode::Confirm));
    Some(engine.at_start(permit.call(), permit.allowed()))
}

/// A call that has not started is judged again in the mode it starts in: it
/// runs as any call there, or does not start where it would now ask.
#[test]
fn a_call_not_started_when_open_is_left_is_judged_again() {
    let mut engine = opened(Standings::default());
    let now = left_open(&mut engine, removes());
    let allowed = now.and_then(Result::ok);
    assert!(
        allowed
            .as_ref()
            .is_some_and(|a| !a.free() && !a.open && a.dropped.is_empty()),
        "{allowed:?}"
    );
    let silent = || Standings {
        operator: Words::default(),
        ..Standings::default()
    };
    let outside = wanted("run", Kind::Shell, "make", r#"{"outside":true}"#);
    let secret = wanted("run", Kind::Shell, "cat key", r#"{"read":["~/.ssh"]}"#);
    for call in [outside, secret, network()] {
        let mut engine = opened(silent());
        let now = left_open(&mut engine, call);
        assert!(
            now.as_ref()
                .is_some_and(|n| n.as_ref().is_err_and(|why| why.contains("approval"))),
            "{now:?}"
        );
    }
}

/// A rule asks, the operator leaves open, then says yes: the yes is for
/// what was named, and the free run it never named is not taken with it.
#[test]
fn an_answer_given_after_leaving_open_holds_only_what_it_named() {
    let mut engine = opened(Standings::default());
    let mut ask = Verdict::deny("rule asks", "choose another call");
    ask.decision = Decision::Ask;
    ask.fix = None;
    let out = judged(&mut engine, removes(), ask.clone());
    assert!(
        !asked(&out) && ran(&out),
        "in open a rule's ask is held: {out:?}"
    );
    let mut engine = asking();
    let out = judged(&mut engine, removes(), ask);
    assert!(asked(&out), "{out:?}");
    let digest = out.iter().find_map(|command| match command {
        Command::Show(View::Asked { detail, .. }) => Some(detail.digest.clone()),
        _ => None,
    });
    let out = engine.step(Event::OperatorAnswer {
        request: RequestId(1),
        answer: Answer::Once,
        words: 0,
        said: None,
        folders: false,
        digest: digest.unwrap_or_default(),
    });
    let allowed = permit(&out).map(Permit::allowed);
    assert!(
        allowed.is_some_and(|a| a.answered && !a.free()),
        "{allowed:?}"
    );
}

/// A child's call is judged again as any other.
#[test]
fn a_childs_call_not_started_when_open_is_left_is_judged_again() {
    let mut engine = opened(Standings::default());
    let spawn = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![wanted("spawn", Kind::Spawn, "reviewer", "{}")],
    });
    let spawned = passed(&mut engine, spawn);
    let child = spawned.iter().find_map(|command| match command {
        Command::Show(View::AgentAdded { agent, .. }) => Some(*agent),
        _ => None,
    });
    let out = engine.step(Event::ModelCalls {
        agent: child.unwrap_or(AgentId::MAIN),
        calls: vec![removes()],
    });
    let out = passed(&mut engine, out);
    let permit = permit(&out).filter(|p| p.call().agent != AgentId::MAIN);
    assert!(permit.is_some(), "{out:?}");
    engine.step(Event::Mode(Mode::Confirm));
    let now = permit.map(|p| engine.at_start(p.call(), p.allowed()));
    assert!(
        now.as_ref()
            .is_some_and(|n| n.as_ref().is_ok_and(|a| !a.free() && !a.open)),
        "{now:?}"
    );
}
