//! A session killed and resumed is the session that was (#456): the host's
//! configuration is a journaled event, so replaying the journal into a bare
//! engine reproduces the live engine's state, and the next event gets the
//! same commands, whatever the host would configure today.
use super::batch::{waits, want};
use super::gate_reach::{Live, said};
use crate::engine::Engine;
use crate::event::{Answer, Count, Event, Setup, Wanted};
use crate::id::{AgentId, CallId};
use crate::replay;
use crate::site::Verdict;
use crate::standings::Reach;
use crate::standings::Standings;
use crate::tool::Kind;
use crate::{engine::RESUMED_SOURCE, event::Released};
use writfold_core::native::approval::Standing;

const MAIN: AgentId = AgentId::MAIN;

fn outside(command: &str) -> Wanted {
    Wanted {
        args: r#"{"outside":true,"why":"test"}"#.into(),
        ..want("shell", Kind::Shell, command)
    }
}

/// Standings that ask for the network and outside the sandbox; the host can
/// make a tree of its own.
fn setup() -> Setup {
    Setup {
        standings: Standings::default().says(&[(Reach::Network, Standing::Ask)]),
        own_trees: true,
        former_addresses: false,
        no_operator: false,
        requests: None,
        compact: None,
    }
}

/// A session where the operator approved a push for the session, and a
/// child then went into a tree of its own.
fn session() -> Live {
    let mut live = Live::new(setup());
    let opened = live.feed(Event::Prompt {
        agent: MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    live.pass_all(&opened);
    let asked = live.feed(Event::ModelCalls {
        agent: MAIN,
        calls: vec![outside("docker compose up")],
    });
    live.pass_all(&asked);
    live.feed(super::ask::answer(&live.engine, 1, Answer::Session));
    let ran = live.feed(Event::ToolReturned {
        call: CallId(1),
        outcome: super::batch::ok("pushed"),
    });
    live.pass_all(&ran);
    let spawned = live.feed(Event::ModelCalls {
        agent: MAIN,
        calls: vec![Wanted {
            args: r#"{"task":"b","tree":"own"}"#.into(),
            ..want("spawn", Kind::Spawn, "own")
        }],
    });
    live.pass_all(&spawned);
    live
}

#[test]
fn a_resumed_session_is_the_engine_that_was_and_decides_alike() {
    let mut live = session();
    assert!(
        live.engine.tree_of(AgentId(1)).is_some(),
        "the child has a tree"
    );
    assert_eq!(live.engine.approvals().len(), 1);

    // Killed here. The resume has only the journal and the digest hook:
    // no standings, no own trees.
    let (resumed, commands) = replay::replay(live.seen.clone());
    assert_eq!(said(&commands), live.all);
    assert_eq!(resumed.applied(), live.engine.applied());
    assert_eq!(resumed.approvals(), live.engine.approvals());
    assert_eq!(resumed.waiting(), live.engine.waiting());
    assert_eq!(resumed.agents(), live.engine.agents());
    for agent in live.engine.agents() {
        assert_eq!(resumed.tree_of(agent), live.engine.tree_of(agent));
        assert_eq!(resumed.may_write(agent), live.engine.may_write(agent));
        assert_eq!(resumed.phase(agent), live.engine.phase(agent));
    }

    // The next thing that happens is decided the same way: a second push is
    // covered by the session approval, and a network call asks.
    let mut resumed = resumed;
    let more = |engine: &mut Engine, n: u8| -> Vec<String> {
        let out = engine.step(Event::ModelCalls {
            agent: MAIN,
            calls: vec![
                outside("docker compose down"),
                Wanted {
                    net: true,
                    shows: Vec::new(),
                    commit: None,
                    ..want("kb", Kind::Kb, &format!("gate run fetch{n}"))
                },
            ],
        });
        let mut all = said(&out);
        for (agent, site, consult, call) in waits(&out) {
            all.extend(said(
                &engine.step(super::children::pass(agent, site, consult, call)),
            ));
        }
        all
    };
    let (a, b) = (more(&mut live.engine, 1), more(&mut resumed, 1));
    assert_eq!(a, b);
}

#[test]
fn a_configuration_said_again_on_resume_applies_from_there_on() {
    let mut live = session();
    let before = replay::replay(live.seen.clone()).0;
    assert!(before.tree_of(AgentId(1)).is_some());
    live.feed(Event::Configure(Box::new(Setup {
        own_trees: false,
        ..setup()
    })));
    let (after, _) = replay::replay(live.seen.clone());
    assert_eq!(after.applied(), live.engine.applied());
    assert_eq!(after.tree_of(AgentId(1)), live.engine.tree_of(AgentId(1)));
}

/// A turn: the prompt's request, by the sources of its notes and where the
/// prompt's own row is among them; then the model ends it.
fn turn(live: &mut Live) -> Vec<String> {
    let asked = live.feed(Event::Prompt {
        agent: MAIN,
        text: "again".into(),
        blocks: Vec::new(),
    });
    let mut out = Vec::new();
    for (agent, site, consult, call) in waits(&asked) {
        out.extend(live.feed(Event::Verdict {
            agent,
            site,
            consult,
            call,
            verdict: Verdict::pass(),
        }));
    }
    let rows = super::batch::released(&out).cloned().unwrap_or_default();
    let done = live.feed(Event::ModelDone { agent: MAIN });
    live.pass_all(&done);
    (rows.iter())
        .filter_map(|row| match row {
            Released::Note { source, .. } => Some(source.clone()),
            Released::Prompt { .. } => Some("prompt".to_owned()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_resume_is_said_once_before_what_is_new_and_again_after_a_rewind() {
    let mut live = Live::new(setup());
    assert_eq!(turn(&mut live), ["prompt"]);
    live.feed(Event::Resumed);
    assert_eq!(turn(&mut live), [RESUMED_SOURCE, "prompt"]);
    assert_eq!(turn(&mut live), ["prompt"]);
    live.feed(Event::Rewound {
        agent: MAIN,
        keep: 1,
        done: true,
    });
    assert_eq!(turn(&mut live), [RESUMED_SOURCE, "prompt"]);
}

/// What a resume found about an uncertain gate call is a row of its own in
/// the next request, once (#1541).
#[test]
fn a_filed_receipt_is_told_with_the_next_request_and_not_again() {
    let mut live = Live::new(setup());
    assert_eq!(turn(&mut live), ["prompt"]);
    live.feed(Event::Uncertain(Count::Filed {
        call: CallId(1),
        what: "gate quick".to_owned(),
        receipt: "gates/receipts/quick-1.toml".to_owned(),
    }));
    assert_eq!(turn(&mut live), [RESUMED_SOURCE, "prompt"]);
    assert_eq!(turn(&mut live), ["prompt"]);
}
