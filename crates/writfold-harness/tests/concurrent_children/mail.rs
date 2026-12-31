//! Operator mail to a running child and single-child cancellation tests (#919).
use super::support::{AsyncTools, ConcurrentModel, Gate, call_step, done, make_inner};
use std::collections::VecDeque;
use std::sync::{
    Arc, PoisonError,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;
use writfold_harness::{
    bus::Sender,
    drive::{Aside, Driver, Heard, Ports},
    engine::Engine,
    event::{Event, View},
    id::AgentId,
    mock::{MemoryJournal, MockPolicy},
    port::{ModelStep, Tools},
    tool::Kind,
};

fn mail_model(writer_child: bool) -> ConcurrentModel {
    let mut model = ConcurrentModel::default();
    let spawn_args = if writer_child {
        r#"{"task":"sleep and check","write":true}"#
    } else {
        r#"{"task":"sleep and check"}"#
    };
    model.scripts.insert(
        AgentId::MAIN,
        VecDeque::from([
            done(vec![call_step("spawn", Kind::Spawn, "sleeper", spawn_args)]),
            done(vec![ModelStep::Text("done".into())]),
        ]),
    );
    model.scripts.insert(
        AgentId(1),
        VecDeque::from([
            done(vec![call_step("run", Kind::Shell, "sleep 45", "")]),
            done(vec![ModelStep::Text("received mail and finished".into())]),
        ]),
    );
    model
}

fn observe_mail_views(
    views: &[View],
    saw_output: &AtomicBool,
    queued: &AtomicBool,
    exited: &AtomicBool,
    release: &Gate,
) {
    for v in views {
        match v {
            View::CallOutput { chunk, .. } if chunk.contains("started sleep 45") => {
                saw_output.store(true, Ordering::SeqCst);
            }
            View::MailQueued {
                from: Sender::Operator,
                to,
                text,
            } if *to == AgentId(1) && text == "check edge case" => {
                assert!(
                    !exited.load(Ordering::SeqCst),
                    "MailQueued must arrive BEFORE the child's tool exits"
                );
                queued.store(true, Ordering::SeqCst);
                release.open();
            }
            _ => {}
        }
    }
}

fn collect_delivery(views: &[View], delivered: &mut bool, refused: &mut Vec<String>) {
    for v in views {
        match v {
            View::MailDelivered {
                from: Sender::Operator,
                to,
                text,
            } if *to == AgentId(1) && text == "check edge case" => *delivered = true,
            View::MailRefused { reason, .. } => refused.push(reason.clone()),
            _ => {}
        }
    }
}

struct MailProbes {
    saw_output: Arc<AtomicBool>,
    sent_mail: Arc<AtomicBool>,
    queued: Arc<AtomicBool>,
    exited: Arc<AtomicBool>,
    release: Arc<Gate>,
}

fn pump_mail_session(
    driver: &mut Driver,
    engine: &mut Engine,
    ports: &mut Ports<'_>,
    probes: &MailProbes,
) -> (bool, Vec<String>) {
    let (ring, rung) = std::sync::mpsc::channel::<()>();
    let (mut delivered, mut refused) = (false, Vec::new());
    for _ in 0..1_000 {
        let ring = ring.clone();
        let (saw_out, sent) = (
            Arc::clone(&probes.saw_output),
            Arc::clone(&probes.sent_mail),
        );
        let (q_l, ex_l, rel_l) = (
            Arc::clone(&probes.queued),
            Arc::clone(&probes.exited),
            Arc::clone(&probes.release),
        );
        let mut live_views = Vec::new();
        let mut show = |views: Vec<View>| {
            observe_mail_views(&views, &saw_out, &q_l, &ex_l, &rel_l);
            live_views.extend(views);
        };
        let mut heard = |_| {
            if saw_out.load(Ordering::SeqCst) && !sent.swap(true, Ordering::SeqCst) {
                return Heard::Event(Event::OperatorMail {
                    from: Sender::Operator,
                    id: None,
                    to: AgentId(1),
                    text: "check edge case".into(),
                });
            }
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
        let Some(views) = driver.pump_beside(engine, ports, Some(&mut aside)) else {
            break;
        };
        observe_mail_views(
            &views,
            &probes.saw_output,
            &probes.queued,
            &probes.exited,
            &probes.release,
        );
        collect_delivery(&live_views, &mut delivered, &mut refused);
        collect_delivery(&views, &mut delivered, &mut refused);
    }
    (delivered, refused)
}

fn run_mail_to_running_child(writer_child: bool, non_blocking: bool) {
    let (inner, _, release, exited) = make_inner();
    let async_tools = AsyncTools::new(Arc::clone(&inner));
    let tools_ref: &dyn Tools = if non_blocking {
        &async_tools
    } else {
        inner.as_ref()
    };
    let mut model = mail_model(writer_child);
    let received_mail = Arc::clone(&model.received_mail);
    let (mut engine, mut policy, mut journal) = (
        Engine::new().0,
        MockPolicy::default(),
        MemoryJournal::default(),
    );
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: tools_ref,
        journal: Some(&mut journal),
    };
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "run sleeper".into(),
        blocks: Vec::new(),
    });
    let probes = MailProbes {
        saw_output: Arc::new(AtomicBool::new(false)),
        sent_mail: Arc::new(AtomicBool::new(false)),
        queued: Arc::new(AtomicBool::new(false)),
        exited,
        release,
    };
    let (delivered, refused) = pump_mail_session(&mut driver, &mut engine, &mut ports, &probes);
    assert!(
        driver.idle()
            && probes.saw_output.load(Ordering::SeqCst)
            && probes.queued.load(Ordering::SeqCst)
    );
    assert!(delivered && refused.is_empty(), "refused={refused:?}");
    let got = received_mail
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    assert_eq!(got, vec![(AgentId(1), "check edge case".to_owned())]);
}

#[test]
fn operator_mail_to_running_readonly_child_queues_immediately_and_delivers() {
    run_mail_to_running_child(false, false);
    run_mail_to_running_child(false, true);
}

#[test]
fn operator_mail_to_running_writer_child_queues_immediately_and_delivers() {
    run_mail_to_running_child(true, false);
    run_mail_to_running_child(true, true);
}

fn cancel_model() -> ConcurrentModel {
    let mut model = ConcurrentModel::default();
    model.scripts.insert(
        AgentId::MAIN,
        VecDeque::from([
            done(vec![
                call_step("spawn", Kind::Spawn, "victim", r#"{"task":"sleep"}"#),
                call_step("spawn", Kind::Spawn, "survivor", r#"{"task":"read"}"#),
            ]),
            done(vec![ModelStep::Text("done".into())]),
        ]),
    );
    model.scripts.insert(
        AgentId(1),
        VecDeque::from([
            done(vec![call_step("run", Kind::Shell, "sleep 45", "")]),
            done(vec![ModelStep::Text("never".into())]),
        ]),
    );
    model.scripts.insert(
        AgentId(2),
        VecDeque::from([
            done(vec![call_step("read", Kind::Read, "ok.rs", "")]),
            done(vec![ModelStep::Text("survivor done".into())]),
        ]),
    );
    model
}

#[test]
fn stopping_one_running_child_cancels_only_that_child_while_sibling_finishes() {
    let (inner, started, _, _) = make_inner();
    let reads_done = Arc::clone(&inner.read.finished);
    let cancelled = Arc::clone(&inner.sleep.cancelled);
    let async_tools = AsyncTools::new(inner);
    let mut model = cancel_model();
    let (mut engine, mut policy) = (Engine::new().0, MockPolicy::default());
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &async_tools,
        journal: None,
    };
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    let (ring, rung) = std::sync::mpsc::channel::<()>();
    let stopped_sent = Arc::new(AtomicBool::new(false));
    let mut survivor_settled = false;
    for _ in 0..1_000 {
        let (ring, started, sent) = (
            ring.clone(),
            Arc::clone(&started),
            Arc::clone(&stopped_sent),
        );
        let mut heard = |_| {
            if started.wait() && !sent.swap(true, Ordering::SeqCst) {
                return Heard::Event(Event::Interrupt { agent: AgentId(1) });
            }
            let _ = rung.recv_timeout(Duration::from_millis(20));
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
        let Some(views) = driver.pump_beside(&mut engine, &mut ports, Some(&mut aside)) else {
            break;
        };
        if views.iter().any(|v| {
            matches!(
                v,
                View::TurnEnded {
                    agent: AgentId(2),
                    how: writfold_harness::turn::Ended::Settled
                }
            )
        }) {
            survivor_settled = true;
        }
    }
    assert!(driver.idle() && survivor_settled);
    assert_eq!(reads_done.load(Ordering::SeqCst), 1);
    assert_eq!(
        cancelled
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len(),
        1
    );
}
