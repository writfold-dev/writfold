//! A gate that declares the network asks the operator like any call that
//! reaches for it (#456). The host says so when the model asks (`Wanted::net`),
//! the engine journals it with the call, and a replay classifies the call
//! exactly as the live session did without asking the host again.
use super::batch::{waits, want};
use crate::engine::Engine;
use crate::event::{Answer, Command, Event, Setup, Wanted};
use crate::id::{AgentId, RequestId};
use crate::replay;
use crate::site::Verdict;
use crate::standings::Reach;
use crate::standings::Standings;
use crate::tool::Kind;
use writfold_core::native::approval::Standing;

const MAIN: AgentId = AgentId::MAIN;

/// The session's configuration: the network asks.
fn asking_network() -> Setup {
    Setup {
        standings: Standings::default().says(&[(Reach::Network, Standing::Ask)]),
        own_trees: false,
        former_addresses: false,
        no_operator: false,
        requests: None,
        compact: None,
    }
}

fn gate(net: bool) -> Wanted {
    Wanted {
        net,
        shows: Vec::new(),
        commit: None,
        ..want("kb", Kind::Kb, "gate run fetches")
    }
}

pub(super) fn said(commands: &[Command]) -> Vec<String> {
    commands.iter().map(|c| format!("{c:?}")).collect()
}

fn asks(commands: &[String]) -> usize {
    commands.iter().filter(|c| c.starts_with("Ask {")).count()
}

fn dispatches(commands: &[String]) -> usize {
    (commands.iter())
        .filter(|c| c.starts_with("Dispatch {"))
        .count()
}

/// An engine with every event it was given and every command it produced,
/// in order.
pub(super) struct Live {
    pub(super) engine: Engine,
    pub(super) seen: Vec<Event>,
    pub(super) all: Vec<String>,
}

impl Live {
    /// A session the host configured with `setup`, as its first event.
    pub(super) fn new(setup: Setup) -> Self {
        let (engine, first) = Engine::new();
        let mut live = Live {
            engine,
            seen: Vec::new(),
            all: said(&first),
        };
        live.feed(Event::Configure(Box::new(setup)));
        live
    }

    pub(super) fn feed(&mut self, event: Event) -> Vec<Command> {
        self.seen.push(event.clone());
        let out = self.engine.step(event);
        self.all.extend(said(&out));
        out
    }

    /// Judge every consultation the commands opened as a pass.
    pub(super) fn pass_all(&mut self, commands: &[Command]) {
        for (agent, site, consult, call) in waits(commands) {
            self.feed(Event::Verdict {
                agent,
                site,
                consult,
                call,
                verdict: Verdict::pass(),
            });
        }
    }
}

/// A session from its prompt, with the gate asked for.
fn live(net: bool) -> Live {
    let mut session = Live::new(asking_network());
    let opened = session.feed(Event::Prompt {
        agent: MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    session.pass_all(&opened);
    let asked = session.feed(Event::ModelCalls {
        agent: MAIN,
        calls: vec![gate(net)],
    });
    session.pass_all(&asked);
    session
}

#[test]
fn a_gate_that_declares_the_network_raises_a_box_and_one_that_does_not_runs() {
    let plain = live(false).all;
    assert_eq!((asks(&plain), dispatches(&plain)), (0, 1), "{plain:?}");
    let session = live(true);
    assert_eq!((asks(&session.all), dispatches(&session.all)), (1, 0));
    assert_eq!(session.engine.waiting(), [RequestId(1)]);
}

#[test]
fn an_approved_gate_replays_to_the_same_box_digest_and_dispatch() {
    let mut session = live(true);
    let digest = (session.engine.asks.first())
        .map(|open| session.engine.digest.of(&open.call))
        .unwrap_or_default();
    assert!(
        digest.contains("net"),
        "the digest names the reach: {digest}"
    );
    session.feed(Event::OperatorAnswer {
        request: RequestId(1),
        answer: Answer::Once,
        words: 2,
        said: None,
        folders: false,
        digest,
    });
    assert_eq!((asks(&session.all), dispatches(&session.all)), (1, 1));

    // Replayed from the journaled events alone: the configuration is among
    // them, and nothing asks the host about the gate again.
    let (replayed, again) = replay::replay(session.seen.clone());
    assert_eq!(said(&again), session.all);
    assert_eq!(replayed.applied(), session.engine.applied());
    assert_eq!(replayed.waiting(), session.engine.waiting());
}

#[test]
fn a_wrong_digest_does_not_approve_the_gate() {
    let mut session = live(true);
    let out = session.feed(Event::OperatorAnswer {
        request: RequestId(1),
        answer: Answer::Once,
        words: 2,
        said: None,
        folders: false,
        digest: "not the digest".into(),
    });
    assert_eq!(dispatches(&said(&out)), 0, "{out:?}");
    assert_eq!(session.engine.waiting(), [RequestId(1)]);
}

/// The session's yes to the network in flow covers what a call would use of
/// it, as a checker of `kb stale` does, and asks nothing for it (#1280).
#[test]
fn the_networks_yes_for_the_session_reaches_what_a_call_would_use() {
    use super::lent::{boxed, judged};
    use crate::wants::{Act, At, Want, Wants};
    use writfold_core::native::approval::Mode;
    let call = |name: &str, kind, must: Vec<Want>, would| {
        let mut call = want(name, kind, "stale");
        call.wants = Some(Ok(Box::new(Wants { must, would })));
        call
    };
    let reach = || Want::new(Act::Reach, At::Beyond, vec!["links".to_owned()]);
    let checkers = || call("kb", Kind::Kb, vec![Want::tree(Act::Kb)], vec![reach()]);
    let holds = |engine: &mut Engine| {
        let out = judged(engine, MAIN, checkers());
        assert!(boxed(&out).is_none(), "a would never asks: {out:?}");
        out.iter().any(|command| match command {
            Command::Dispatch { permit } => permit.allowed().holds(Act::Reach, At::Beyond),
            _ => false,
        })
    };
    // No file says a word of the network.
    let silent = || {
        let mut engine = super::batch::started().with_standings(Standings {
            operator: Default::default(),
            ..Standings::default()
        });
        engine.mode = Some(Mode::Flow);
        engine
    };
    assert!(!holds(&mut silent()), "nothing holds the network yet");
    let mut engine = silent();
    let asks = vec![Want::new(Act::Reach, At::Beyond, vec!["curl".to_owned()])];
    let out = judged(
        &mut engine,
        MAIN,
        call("run", Kind::Shell, asks, Vec::new()),
    );
    assert!(boxed(&out).is_some(), "{out:?}");
    let digest = engine
        .asks
        .first()
        .map(|open| engine.digest.of(&open.call))
        .unwrap_or_default();
    let out = engine.step(Event::OperatorAnswer {
        request: RequestId(1),
        answer: Answer::Session,
        words: 0,
        said: None,
        folders: false,
        digest,
    });
    for command in out {
        if let Command::Dispatch { permit } = command {
            let back = engine.step(Event::ToolReturned {
                call: permit.call().id,
                outcome: super::batch::ok("done"),
            });
            for (agent, site, consult, call) in waits(&back) {
                engine.step(super::children::pass(agent, site, consult, call));
            }
        }
    }
    assert!(holds(&mut engine), "the session's yes reaches it");
}
