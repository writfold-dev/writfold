//! `adopt AGENT` and a child's own tree (#526), seen through the engine:
//! the engine tells the edge to make the tree, waits for it to be sealed
//! before the child's report returns, names what was sealed in the report,
//! and hands `adopt` to the edge only when the proved `fleet::taking` says
//! the caller may take that child's work.
use super::batch::{started, want};
use super::fleet::{settle, spawn_wanted};
use crate::engine::{Engine, Tree};
use crate::event::{Command, Event, Released};
use crate::id::AgentId;
use crate::tool::{Kind, Status};

const NOTE: &str = "# tree=own base=abc commit=def changed=1: a.rs";

fn spawned(engine: &mut Engine, args: &str) -> (Vec<Command>, AgentId) {
    let first = engine.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: vec![spawn_wanted("w", args)],
    });
    let (all, kids) = settle(engine, first);
    (all, kids.first().copied().unwrap_or(AgentId::MAIN))
}

fn adopt(engine: &mut Engine, who: AgentId, address: &str) -> Vec<Command> {
    let wanted = crate::event::Wanted {
        wants: None,
        unread: false,
        net: false,
        shows: Vec::new(),
        commit: None,
        tool: "adopt".into(),
        kind: Kind::Write,
        subject: address.into(),
        args: String::new(),
    };
    let first = engine.step(Event::ModelCalls {
        agent: who,
        calls: vec![wanted],
    });
    settle(engine, first).0
}

/// What the model was told for its calls, in the commands.
fn told(commands: &[Command]) -> String {
    let mut all = String::new();
    for command in commands {
        if let Command::Request { released, .. } = command {
            for item in released {
                match item {
                    Released::Result { outcome, .. } => all.push_str(&outcome.text),
                    Released::Note { text, .. } => all.push_str(text),
                    Released::Refusal { reason, .. } => all.push_str(reason),
                    _ => {}
                }
                all.push('\n');
            }
        }
    }
    all
}

/// The child's turn is interrupted, sealed (when it has a tree of its own)
/// and its report returned to its parent.
fn ended(engine: &mut Engine, kid: AgentId) {
    let mut all = engine.step(Event::Interrupt { agent: kid });
    if all.iter().any(|c| matches!(c, Command::Seal { .. })) {
        all.extend(engine.step(Event::Sealed {
            agent: kid,
            note: NOTE.into(),
        }));
    }
    settle(engine, all);
}

fn dispatched(commands: &[Command]) -> Vec<(String, String)> {
    (commands.iter())
        .filter_map(|c| match c {
            Command::Dispatch { permit } => {
                Some((permit.call().tool.clone(), permit.call().args.clone()))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_child_given_its_own_tree_is_announced_to_the_edge() {
    let mut engine = started().with_own_trees();
    let (all, kid) = spawned(&mut engine, r#"{"task":"go","tree":"own"}"#);
    let announced = all
        .iter()
        .any(|c| matches!(c, Command::Tree { agent, number } if *agent == kid && *number == 1));
    assert!(announced, "{all:?}");
    assert!(matches!(engine.tree_of(kid), Some(Tree::Own(1))));
}

#[test]
fn the_report_waits_for_the_seal_and_names_what_was_sealed() {
    let mut engine = started().with_own_trees();
    let (_, kid) = spawned(&mut engine, r#"{"task":"go","tree":"own"}"#);
    let stopped = engine.step(Event::Interrupt { agent: kid });
    let sealing = stopped
        .iter()
        .any(|c| matches!(c, Command::Seal { agent } if *agent == kid));
    assert!(sealing, "{stopped:?}");
    assert!(
        told(&stopped).is_empty(),
        "the report returned before the seal: {stopped:?}"
    );
    let sealed = engine.step(Event::Sealed {
        agent: kid,
        note: NOTE.into(),
    });
    let text = told(&settle(&mut engine, sealed).0);
    assert!(text.contains(NOTE), "{text}");
}

#[test]
fn the_parent_adopts_an_ended_child_and_the_edge_is_told_which() {
    let mut engine = started().with_own_trees();
    let (_, kid) = spawned(&mut engine, r#"{"task":"go","tree":"own"}"#);
    ended(&mut engine, kid);
    let out = adopt(&mut engine, AgentId::MAIN, "main/w");
    assert_eq!(dispatched(&out), [("adopt".to_owned(), kid.0.to_string())]);
}

fn formerly_ambiguous() -> Engine {
    let mut engine = started().with_own_trees();
    engine.former_addresses = true;
    for name in ["x#2", "x"] {
        let first = engine.step(Event::ModelCalls {
            agent: AgentId::MAIN,
            calls: vec![spawn_wanted(name, r#"{"task":"go","tree":"own"}"#)],
        });
        let (_, kids) = settle(&mut engine, first);
        ended(&mut engine, kids[0]);
    }
    assert_eq!(engine.at_address("main/x#2").len(), 2);
    engine
}

#[test]
fn replay_keeps_the_recorded_result_of_an_old_ambiguous_adoption() {
    let mut engine = formerly_ambiguous();
    let main = AgentId::MAIN;
    let mut wanted = want("adopt", Kind::Write, "main/x#2");
    wanted.args.clear();
    let first = engine.step(Event::ModelCalls {
        agent: main,
        calls: vec![wanted],
    });
    let (agent, site, wait, call) = super::batch::waits(&first)[0];
    let id = call.unwrap_or(crate::id::CallId(0));
    let events = [
        super::children::pass(agent, site, wait, call),
        Event::ToolReturned {
            call: id,
            outcome: super::batch::ok("adopted commit abc"),
        },
    ];
    let (mut again, commands) =
        crate::replay::replay_in(engine, Vec::new(), events, &mut crate::mock::demo::model());
    let all = settle(&mut again, commands).0;
    assert!(told(&all).contains("adopted commit abc"), "{all:?}");
}

#[test]
fn an_ambiguous_former_address_never_adopts_the_first_child() {
    let mut engine = formerly_ambiguous();
    let out = adopt(&mut engine, AgentId::MAIN, "main/x#2");
    assert!(dispatched(&out).is_empty());
    assert!(told(&out).contains("names more than one agent"));
}

#[test]
fn a_child_still_running_a_shared_child_and_a_stranger_are_refused_with_nothing_dispatched() {
    let mut engine = started().with_own_trees();
    let (_, kid) = spawned(&mut engine, r#"{"task":"go","tree":"own"}"#);
    // The child calls adopt on its own parent: not its child.
    let out = adopt(&mut engine, kid, "main");
    assert!(dispatched(&out).is_empty());
    assert!(engine.waiting().is_empty());
    let mut shared = started().with_own_trees();
    let (_, kid) = spawned(&mut shared, "go");
    ended(&mut shared, kid);
    let out = adopt(&mut shared, AgentId::MAIN, "main/w");
    assert!(dispatched(&out).is_empty());
    assert!(
        told(&out).contains("worked in the shared tree"),
        "{}",
        told(&out)
    );
    let out = adopt(&mut shared, AgentId::MAIN, "main/nobody");
    assert!(told(&out).contains("no agent is at address main/nobody"));
    let _ = (want, Status::Ok);
}

#[test]
fn a_child_without_every_right_is_said_before_its_tree() {
    let mut engine = started().with_own_trees();
    let (all, _) = spawned(&mut engine, r#"{"task":"go","tree":"own"}"#);
    let at = |wanted: fn(&Command) -> bool| all.iter().position(wanted);
    let held = at(|one| matches!(one, Command::HeldIn));
    let tree = at(|one| matches!(one, Command::Tree { .. }));
    assert!(held.is_some() && held < tree, "{all:?}");
}
