//! Deterministic integration tests for `#919`:
//! - Three children spawned in one response run tools concurrently so two
//!   readers finish and emit `ToolReturned` before a slow sibling's barrier is
//!   released (tested in both scoped and non-blocking `Tools::start_call` modes).
//! - Operator mail to a running child queues immediately and delivers on the
//!   child's next request (see `mail.rs`).
#[path = "concurrent_children/batch_apart.rs"]
mod batch_apart;
#[path = "concurrent_children/mail.rs"]
mod mail;
#[path = "concurrent_children/support.rs"]
mod support;

use std::collections::VecDeque;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use std::time::Duration;
use support::{AsyncTools, ConcurrentModel, Gate, call_step, done, make_inner, views_of};
use writfold_harness::{
    drive::{Aside, Driver, Heard, Ports},
    engine::Engine,
    event::{Event, View},
    id::AgentId,
    mock::{MemoryJournal, MockPolicy},
    port::{ModelStep, Tools},
    replay::replay,
    tool::Kind,
};

fn three_children_model() -> ConcurrentModel {
    let mut model = ConcurrentModel::default();
    model.scripts.insert(
        AgentId::MAIN,
        VecDeque::from([
            done(vec![
                call_step("spawn", Kind::Spawn, "sleeper", r#"{"task":"sleep"}"#),
                call_step("spawn", Kind::Spawn, "model", r#"{"task":"read model"}"#),
                call_step("spawn", Kind::Spawn, "book", r#"{"task":"read book"}"#),
            ]),
            done(vec![ModelStep::Text("all three done".into())]),
        ]),
    );
    model.scripts.insert(
        AgentId(1),
        VecDeque::from([
            done(vec![call_step("run", Kind::Shell, "sleep 45", "")]),
            done(vec![ModelStep::Text("slept".into())]),
        ]),
    );
    model.scripts.insert(
        AgentId(2),
        VecDeque::from([
            done(vec![call_step(
                "read",
                Kind::Read,
                "ledgerlite/model.py",
                "",
            )]),
            done(vec![ModelStep::Text("read model".into())]),
        ]),
    );
    model.scripts.insert(
        AgentId(3),
        VecDeque::from([
            done(vec![call_step(
                "read",
                Kind::Read,
                "ledgerlite/book.py",
                "",
            )]),
            done(vec![ModelStep::Text("read book".into())]),
        ]),
    );
    model
}

fn note_reader_done(views: &[View], exited: &AtomicBool, done_count: &AtomicUsize, release: &Gate) {
    for v in views {
        if let View::TurnEnded { agent, .. } = v
            && matches!(*agent, AgentId(2) | AgentId(3))
        {
            assert!(
                !exited.load(Ordering::SeqCst),
                "reader {agent:?} only finished after sleeper exited"
            );
            if done_count.fetch_add(1, Ordering::SeqCst) + 1 >= 2 {
                release.open();
            }
        }
    }
}

fn assert_returned_before_sleeper(journal: MemoryJournal, mut all_views: Vec<View>) {
    let subjects: Vec<String> = journal
        .events
        .iter()
        .filter_map(|ev| match ev {
            Event::ToolReturned { outcome, .. } => Some(outcome.text.clone()),
            _ => None,
        })
        .collect();
    let sleep_pos = subjects.iter().position(|t| t == "finished sleep 45");
    let model_pos = subjects
        .iter()
        .position(|t| t == "contents of ledgerlite/model.py");
    let book_pos = subjects
        .iter()
        .position(|t| t == "contents of ledgerlite/book.py");
    assert!(
        matches!((model_pos, book_pos, sleep_pos), (Some(m), Some(b), Some(s)) if m < s && b < s),
        "both readers must return before sleeper: {subjects:?}"
    );
    let (_, replayed) = replay(journal.events);
    all_views.retain(|v| !matches!(v, View::Owes { .. }));
    assert_eq!(views_of(replayed), all_views);
}

fn run_three_children(non_blocking: bool) {
    let (inner, _, release, exited) = make_inner();
    let reads_done = Arc::clone(&inner.read.finished);
    let async_tools = AsyncTools::new(Arc::clone(&inner));
    let tools_ref: &dyn Tools = if non_blocking {
        &async_tools
    } else {
        inner.as_ref()
    };
    let mut model = three_children_model();
    let (mut engine, initial) = Engine::new();
    let (mut policy, mut journal) = (MockPolicy::default(), MemoryJournal::default());
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: tools_ref,
        journal: Some(&mut journal),
    };
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "inspect all three".into(),
        blocks: Vec::new(),
    });
    let (ring, rung) = std::sync::mpsc::channel::<()>();
    let finished_before = Arc::new(AtomicUsize::new(0));
    let mut all_views = views_of(initial);
    for _ in 0..1_000 {
        let (ring, rel, ex, cnt) = (
            ring.clone(),
            Arc::clone(&release),
            Arc::clone(&exited),
            Arc::clone(&finished_before),
        );
        let mut live_views = Vec::new();
        let mut show = |views: Vec<View>| {
            note_reader_done(&views, &ex, &cnt, &rel);
            live_views.extend(views);
        };
        let mut heard = |_| {
            let _ = rung.recv_timeout(Duration::from_millis(20));
            Heard::Woken
        };
        let mut aside = Aside {
            heard: &mut heard,
            show: &mut show,
            wake: Arc::new(move || {
                let _ = ring.send(());
            }),
            now: &mut || 0,
        };
        let Some(views) = driver.pump_beside(&mut engine, &mut ports, Some(&mut aside)) else {
            break;
        };
        note_reader_done(&views, &exited, &finished_before, &release);
        all_views.extend(live_views);
        all_views.extend(views);
    }
    assert!(driver.idle());
    assert_eq!(finished_before.load(Ordering::SeqCst), 2);
    assert_eq!(reads_done.load(Ordering::SeqCst), 2);
    assert_returned_before_sleeper(journal, all_views);
}

#[test]
fn three_children_readers_finish_before_slow_sibling_barrier_releases_scoped() {
    run_three_children(false);
}

#[test]
fn three_children_readers_finish_before_slow_sibling_barrier_releases_nonblocking() {
    run_three_children(true);
}
