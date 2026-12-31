//! Counted gates for a fleet (#1843): every gate asserts counts and order,
//! never wall-clock time.
#[path = "fleet_gates/support.rs"]
mod support;

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use support::{GIVE_UP, GateModel, Log, before, call, done_steps, make_tools};
use writfold_harness::{
    drive::{Aside, Driver, Heard, Ports},
    engine::Engine,
    event::Event,
    id::AgentId,
    mock::{MemoryJournal, MockPolicy},
    port::ModelStep,
    tool::Kind,
};

/// Gate 1 (#1843): starting a child with no tree of its own starts 0 processes
/// (`grow` not called, 0 commands) and makes 0 model requests before its own first.
#[test]
fn child_with_no_own_tree_starts_zero_processes_and_zero_extra_requests() {
    let log = Arc::new(Log::default());
    let tools = make_tools(&log, None);
    let mut model = GateModel {
        log: log.clone(),
        ..GateModel::default()
    };
    model.scripts.insert(
        AgentId::MAIN,
        VecDeque::from([
            (
                None,
                done_steps(vec![call(
                    "spawn",
                    Kind::Spawn,
                    "scout",
                    r#"{"task":"look"}"#,
                )]),
            ),
            (None, done_steps(vec![ModelStep::Text("done".into())])),
        ]),
    );
    model.scripts.insert(
        AgentId(1),
        VecDeque::from([(None, done_steps(vec![ModelStep::Text("looked".into())]))]),
    );
    let (mut engine, _) = Engine::new();
    let (mut policy, mut journal) = (MockPolicy::default(), MemoryJournal::default());
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    let _ = driver.settle(&mut engine, &mut ports, 500);
    assert!(driver.idle());
    assert_eq!(tools.grows.load(Ordering::SeqCst), 0);
    assert_eq!(tools.run.started.load(Ordering::SeqCst), 0);
    let sent: Vec<String> = log
        .rows()
        .into_iter()
        .filter(|row| row.starts_with("sent "))
        .collect();
    assert_eq!(sent, ["sent 0#1", "sent 1#1", "sent 0#2"]);
}

/// Gate 3 (#1843): a child beside a slow sibling sends its next request before
/// the sibling's answer arrives.
#[test]
fn child_beside_slow_sibling_sends_next_request_before_sibling_answers() {
    let log = Arc::new(Log::default());
    let tools = make_tools(&log, None);
    let mut model = GateModel {
        log: log.clone(),
        ..GateModel::default()
    };
    model.scripts.insert(
        AgentId::MAIN,
        VecDeque::from([(
            None,
            done_steps(vec![
                call("spawn", Kind::Spawn, "slow", r#"{"task":"wait"}"#),
                call("spawn", Kind::Spawn, "quick", r#"{"task":"read"}"#),
            ]),
        )]),
    );
    model.scripts.insert(
        AgentId(1),
        VecDeque::from([(
            Some("sent 2#2"),
            done_steps(vec![ModelStep::Text("slow".into())]),
        )]),
    );
    model.scripts.insert(
        AgentId(2),
        VecDeque::from([
            (None, done_steps(vec![call("read", Kind::Read, "a.rs", "")])),
            (None, done_steps(vec![ModelStep::Text("quick".into())])),
        ]),
    );
    let (mut engine, _) = Engine::new();
    let mut policy = MockPolicy::default();
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    let _ = driver.settle(&mut engine, &mut ports, 500);
    assert!(driver.idle());
    assert!(before(&log, "sent 2#2", "answered 1#1"), "{:?}", log.rows());
}

fn two_readers_beside_command_model(log: &Arc<Log>) -> GateModel {
    let mut model = GateModel {
        log: log.clone(),
        ..GateModel::default()
    };
    model.scripts.insert(
        AgentId::MAIN,
        VecDeque::from([(
            None,
            done_steps(vec![
                call(
                    "spawn",
                    Kind::Spawn,
                    "cmd",
                    r#"{"task":"cmd","write":true}"#,
                ),
                call("spawn", Kind::Spawn, "r1", r#"{"task":"r1"}"#),
                call("spawn", Kind::Spawn, "r2", r#"{"task":"r2"}"#),
            ]),
        )]),
    );
    model.scripts.insert(
        AgentId(1),
        VecDeque::from([
            (
                None,
                done_steps(vec![call("run", Kind::Shell, "build", "")]),
            ),
            (None, done_steps(vec![ModelStep::Text("built".into())])),
        ]),
    );
    for (id, wait_for, file, reply) in [
        (2, "run#1 starts", "a.rs", "read a"),
        (3, "answered 2#1", "b.rs", "read b"),
    ] {
        model.scripts.insert(
            AgentId(id),
            VecDeque::from([
                (
                    Some(wait_for),
                    done_steps(vec![call("read", Kind::Read, file, "")]),
                ),
                (None, done_steps(vec![ModelStep::Text(reply.into())])),
            ]),
        );
    }
    model
}

/// Gate 4 (#1843): two readers beside a running command.
///
/// Under Step 1 (`#1837`), both readers' requests leave and arrive while the
/// command runs and both reads execute cleanly; full concurrent tool execution
/// (`before(&log, "read#2 ends", "run#1 ends")`) activates when `#919` part 2
/// (v0.7.0-dev.13, behind `#1678`/`#1842`) lands.
#[test]
fn two_readers_beside_a_command() {
    let log = Arc::new(Log::default());
    let tools = make_tools(&log, Some("answered 3#1"));
    let mut model = two_readers_beside_command_model(&log);
    let (mut engine, _) = Engine::new();
    let mut policy = MockPolicy::default();
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    let _ = driver.settle(&mut engine, &mut ports, 1_000);
    assert!(driver.idle());
    assert!(
        before(&log, "answered 2#1", "run#1 ends"),
        "{:?}",
        log.rows()
    );
    assert!(
        before(&log, "answered 3#1", "run#1 ends"),
        "{:?}",
        log.rows()
    );
    assert_eq!(tools.read.started.load(Ordering::SeqCst), 2);
    assert_eq!(tools.run.started.load(Ordering::SeqCst), 1);
}

fn waiting_parent_model(log: &Arc<Log>) -> GateModel {
    let mut model = GateModel {
        log: log.clone(),
        ..GateModel::default()
    };
    model.scripts.insert(
        AgentId::MAIN,
        VecDeque::from([
            (
                None,
                done_steps(vec![call(
                    "spawn",
                    Kind::Spawn,
                    "worker",
                    r#"{"task":"work"}"#,
                )]),
            ),
            (None, done_steps(vec![ModelStep::Text("done".into())])),
        ]),
    );
    model.scripts.insert(
        AgentId(1),
        VecDeque::from([(
            Some("waiting"),
            done_steps(vec![ModelStep::Text("report".into())]),
        )]),
    );
    model
}

/// Gate 5 (#1843): 0 spurious/timer wakeups while a parent waits on a child
/// and nothing arrives.
#[test]
fn zero_wakeups_while_parent_waits_and_nothing_arrives() {
    let log = Arc::new(Log::default());
    let tools = make_tools(&log, None);
    let mut model = waiting_parent_model(&log);
    let (mut engine, mut policy) = (Engine::new().0, MockPolicy::default());
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    let (ring, rung) = std::sync::mpsc::channel();
    let waits = Arc::new(AtomicUsize::new(0));
    let timer_dues = Arc::new(AtomicUsize::new(0));
    let (waits_in, dues_in, log_in) = (waits.clone(), timer_dues.clone(), log.clone());
    let mut heard = |due: Option<u64>| {
        if due.is_some() {
            dues_in.fetch_add(1, Ordering::SeqCst);
        }
        waits_in.fetch_add(1, Ordering::SeqCst);
        if log_in.at("sent 1#1").is_some() && log_in.at("waiting").is_none() {
            log_in.say("waiting");
        }
        assert!(rung.recv_timeout(GIVE_UP).is_ok(), "wake never arrived");
        Heard::Woken
    };
    let mut aside = Aside {
        heard: &mut heard,
        show: &mut |_| {},
        wake: Arc::new(move || {
            let _ = ring.send(());
        }),
        now: &mut || 0,
    };
    for _ in 0..500 {
        if driver
            .pump_beside(&mut engine, &mut ports, Some(&mut aside))
            .is_none()
        {
            break;
        }
    }
    assert!(driver.idle());
    assert_eq!(timer_dues.load(Ordering::SeqCst), 0);
    assert!(waits.load(Ordering::SeqCst) <= 3);
}

/// Gate 6 (#1843): a response with nine calls produces nine results.
#[test]
fn response_with_nine_calls_produces_nine_results() {
    let log = Arc::new(Log::default());
    let tools = make_tools(&log, None);
    let mut model = GateModel {
        log: log.clone(),
        ..GateModel::default()
    };
    let nine: Vec<ModelStep> = (1..=9)
        .map(|n| call("read", Kind::Read, &format!("f{n}.rs"), ""))
        .collect();
    model.scripts.insert(
        AgentId::MAIN,
        VecDeque::from([
            (None, done_steps(nine)),
            (None, done_steps(vec![ModelStep::Text("all nine".into())])),
        ]),
    );
    let (mut engine, _) = Engine::new();
    let (mut policy, mut journal) = (MockPolicy::default(), MemoryJournal::default());
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    let _ = driver.settle(&mut engine, &mut ports, 1_000);
    assert!(driver.idle());
    assert_eq!(tools.read.started.load(Ordering::SeqCst), 9);
    let returned = journal
        .events
        .iter()
        .filter(|e| matches!(e, Event::ToolReturned { .. }))
        .count();
    assert_eq!(returned, 9);
    assert_eq!(model.received_results.get(&AgentId::MAIN).copied(), Some(9));
}
