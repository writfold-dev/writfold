//! A gate that declares the network asks the operator like any call that
//! reaches for it (#456). The host says so when the model asks (`Wanted::net`),
//! the engine journals it with the call, and a replay classifies the call
//! exactly as the live session did without asking the host again.
use super::batch::{waits, want};
use crate::engine::Engine;
use crate::event::{Answer, Command, Event, Wanted};
use crate::id::{AgentId, RequestId};
use crate::replay;
use crate::site::Verdict;
use crate::standings::Standings;
use crate::tool::Kind;
use writfold_core::native::approval::Standing;

const MAIN: AgentId = AgentId::MAIN;

/// The session's standings: the network asks.
fn asking_network(engine: Engine) -> Engine {
    engine.with_standings(Standings {
        network: Standing::Ask,
        ..Standings::default()
    })
}

fn gate(net: bool) -> Wanted {
    Wanted {
        net,
        ..want("kb", Kind::Kb, "gate run fetches")
    }
}

fn said(commands: &[Command]) -> Vec<String> {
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
struct Live {
    engine: Engine,
    seen: Vec<Event>,
    all: Vec<String>,
}

impl Live {
    fn new() -> Self {
        let (engine, first) = Engine::new();
        let all = said(&first);
        Live {
            engine: asking_network(engine),
            seen: Vec::new(),
            all,
        }
    }

    fn feed(&mut self, event: Event) -> Vec<Command> {
        self.seen.push(event.clone());
        let out = self.engine.step(event);
        self.all.extend(said(&out));
        out
    }

    /// Judge every consultation the commands opened as a pass.
    fn pass_all(&mut self, commands: &[Command]) {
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
    let mut session = Live::new();
    let opened = session.feed(Event::Prompt {
        agent: MAIN,
        text: "go".into(),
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
        digest,
    });
    assert_eq!((asks(&session.all), dispatches(&session.all)), (1, 1));

    // Replayed as the live session was configured, from the journaled
    // events alone: nothing asks the host about the gate again.
    let (fresh, first) = Engine::new();
    let (replayed, again) = replay::replay_in(asking_network(fresh), first, session.seen.clone());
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
        digest: "not the digest".into(),
    });
    assert_eq!(dispatches(&said(&out)), 0, "{out:?}");
    assert_eq!(session.engine.waiting(), [RequestId(1)]);
}
