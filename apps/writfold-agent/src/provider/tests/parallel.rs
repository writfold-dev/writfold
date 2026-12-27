//! Children that are started together run together (#526): one recorded
//! response holds two `spawn` calls; both children are asked at the same
//! time, and both reports come back to the parent, in the order written.
use super::loopback::serve_by_content;
use super::*;
use crate::provider::{Adapter, Endpoint, Secret};
use std::sync::atomic::Ordering;
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Event, View},
    id::AgentId,
    mock::{MemoryJournal, MockPolicy, MockTools},
};

/// The recorded text response, saying `said` instead.
fn saying(said: &str) -> String {
    TEXT.replace("is open.", said).replace("Café", "")
}

const TWO_SPAWNS: &str = include_str!("../fixtures/two_spawns.sse");

#[test]
fn two_spawn_calls_in_one_response_start_two_children_at_once_and_both_reports_return() {
    let key = Secret::new(KEY.into()).unwrap_or_else(|_| std::process::abort());
    // The parent's first request has neither a child's task nor a result;
    // a child's request holds its task; the parent's second holds results.
    let (base, traffic) = serve_by_content(
        vec![
            ("function_call_output", saying("Both are in.")),
            ("task-alpha", saying("alpha found a")),
            ("task-beta", saying("beta found b")),
            ("", TWO_SPAWNS.to_owned()),
        ],
        std::time::Duration::from_millis(400),
    );
    let mut adapter = Adapter::new(Endpoint::new(base, key), "test-model".into());
    let (mut engine, _) = Engine::new();
    let (mut policy, mut journal) = (MockPolicy::default(), MemoryJournal::default());
    let tools = MockTools { tools: vec![] };
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "look at both".into(),
    });
    let mut ports = Ports {
        model: &mut adapter,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    let views = driver.settle(&mut engine, &mut ports, 400);
    assert_eq!(
        traffic.most_at_once.load(Ordering::SeqCst),
        2,
        "the two children were asked one after the other"
    );
    let bodies = traffic.bodies.lock().map(|b| b.clone()).unwrap_or_default();
    assert_eq!(
        bodies.len(),
        4,
        "the parent, two children, the parent again"
    );
    let last = bodies
        .iter()
        .find(|body| body.contains("function_call_output"))
        .cloned()
        .unwrap_or_default();
    let (a, b) = (last.find("alpha found a"), last.find("beta found b"));
    assert!(
        a.is_some() && b.is_some() && a < b,
        "both reports, in the order written: {last}"
    );
    assert!(
        last.contains(r#""call_id":"call_alpha""#) && last.contains(r#""call_id":"call_beta""#)
    );
    assert!(
        views
            .iter()
            .any(|v| matches!(v, View::Text { text, .. } if text.contains("Both are in.")))
    );
}

/// A fleet of children is a queue (#532): 64 ready at once, at most the
/// pool's width in flight, started in the order given, and each answered.
#[test]
fn sixty_four_children_ready_together_are_at_most_eight_in_flight_and_start_in_order() {
    let key = Secret::new(KEY.into()).unwrap_or_else(|_| std::process::abort());
    let (base, traffic) = serve_by_content(
        vec![("", saying("seen"))],
        std::time::Duration::from_millis(40),
    );
    let mut adapter = Adapter::new(Endpoint::new(base, key), "test-model".into());
    let asks: Vec<(AgentId, Vec<writfold_harness::event::Released>)> = (1..=64u32)
        .map(|n| {
            let prompt = writfold_harness::event::Released::Prompt {
                text: format!("task-{n:02}"),
            };
            (AgentId(n), vec![prompt])
        })
        .collect();
    let steps = writfold_harness::port::Model::next_many(&mut adapter, &asks);
    assert_eq!(steps.len(), 64);
    assert!(steps.iter().all(|one| !one.is_empty()), "{steps:?}");
    let most = traffic.most_at_once.load(Ordering::SeqCst);
    assert!(
        (2..=crate::provider::pool::WIDTH).contains(&most),
        "{most} in flight"
    );
    // Arrival order may swap neighbours in flight together, never more: no
    // request arrives after eight that were given behind it.
    let bodies = traffic.bodies.lock().map(|b| b.clone()).unwrap_or_default();
    let order: Vec<usize> = bodies
        .iter()
        .filter_map(|body| {
            let at = body.find("task-")? + 5;
            body.get(at..at + 2)?.parse().ok()
        })
        .collect();
    assert_eq!(order.len(), 64, "{order:?}");
    for (place, n) in order.iter().enumerate() {
        let behind = order[..place].iter().filter(|before| *before > n).count();
        assert!(
            behind < crate::provider::pool::WIDTH,
            "{n} came late: {order:?}"
        );
    }
}
