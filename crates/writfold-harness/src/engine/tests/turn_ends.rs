//! Whatever ends a turn, what it owns ends with it (#1850, #1835).
use super::batch::{released, started, waits};
use super::children::pass;
use super::cut::{judged, stop_and_go_on, two_at_work};
use super::mail::{consult_for, round_trip, send, session, views};
use super::{must, prompted};
use crate::bus::Sender;
use crate::engine::{Engine, cut::UNCHECKED};
use crate::event::{Command, Event, Released, View};
use crate::id::{AgentId, CallId, Consult};
use crate::site::{Injection, Site, Verdict};
use crate::turn::Phase;
use writfold_core::guard::Decision;

/// Mail for `child` is held at `mail-deliver`: its next request waits.
fn holding(engine: &mut Engine, child: AgentId) -> Consult {
    send(engine, child, "also this");
    let held = round_trip(engine, child);
    let judged = consult_for(&held, Site::MailDeliver);
    assert!(judged.is_some(), "mail-deliver was not asked: {held:?}");
    judged.unwrap_or(Consult(0))
}

fn returned(commands: &[Command]) -> bool {
    views(commands)
        .iter()
        .any(|view| matches!(view, View::MailBounced { .. }))
}

fn asks_for(commands: &[Command], who: AgentId) -> bool {
    commands
        .iter()
        .any(|command| matches!(command, Command::Request { agent, .. } if *agent == who))
}

/// The verdict that comes after the end sends nothing.
fn late(engine: &mut Engine, child: AgentId, consult: Consult) {
    let sent = engine.step(Event::Verdict {
        agent: child,
        site: Site::MailDeliver,
        consult,
        call: None,
        verdict: Verdict::pass(),
    });
    assert!(!asks_for(&sent, child), "{sent:?}");
    assert!(
        !views(&sent)
            .iter()
            .any(|view| matches!(view, View::MailDelivered { .. })),
        "{sent:?}"
    );
}

#[test]
fn a_stop_of_the_parent_returns_what_a_child_holds_and_sends_nothing_for_it() {
    let (mut engine, child) = session();
    let consult = holding(&mut engine, child);
    let stop = engine.step(Event::Interrupt {
        agent: AgentId::MAIN,
    });
    assert!(returned(&stop), "{stop:?}");
    assert_eq!(engine.phase(child), Some(Phase::Idle));
    late(&mut engine, child, consult);
}

#[test]
fn a_refused_report_ends_the_parents_turn_and_every_child_of_it() {
    let mut engine = super::batch::started();
    let kids = two_at_work(&mut engine);
    let held = holding(&mut engine, kids[0]);
    let (consult, call) = judged(&mut engine, kids[1]);
    let mut deny = Verdict::pass();
    deny.decision = Decision::Deny.into();
    deny.reason = "the report cites nothing".into();
    let ended = engine.step(Event::Verdict {
        agent: AgentId::MAIN,
        site: Site::SubagentReturn,
        consult,
        call,
        verdict: deny,
    });
    assert_eq!(engine.phase(AgentId::MAIN), Some(Phase::Idle));
    assert_eq!(engine.phase(kids[0]), Some(Phase::Idle));
    assert!(returned(&ended), "{ended:?}");
    assert!(!asks_for(&ended, kids[0]), "{ended:?}");
    late(&mut engine, kids[0], held);
    let rows = stop_and_go_on(&mut engine);
    let said: Vec<String> = (rows.iter())
        .filter_map(|row| match row {
            Released::Result { outcome, .. } => Some(outcome.text.clone()),
            Released::Note { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect();
    let all = said.join("\n");
    assert!(
        all.contains("stopped: the turn ended while main/one"),
        "{all}"
    );
    assert!(all.contains("the last turn ended; its children"), "{all}");
    assert!(!all.contains("interrupted"), "{all}");
}

fn report_passed(consult: Consult, call: Option<CallId>) -> Event {
    let mut verdict = Verdict::recorded("ledger:spawn");
    verdict.injected.push(Injection {
        source: "subagent-return".into(),
        text: "attestation owed".into(),
        required: false,
    });
    Event::Verdict {
        agent: AgentId::MAIN,
        site: Site::SubagentReturn,
        consult,
        call,
        verdict,
    }
}

#[test]
fn a_late_report_and_its_note_reach_the_request_held_for_mail() {
    let mut engine = started();
    let kids = two_at_work(&mut engine);
    let (consult, call) = judged(&mut engine, kids[1]);
    let main = AgentId::MAIN;
    assert!(
        engine
            .queue(Sender::Agent(kids[0]), "main", "also this".into())
            .is_ok()
    );
    engine.step(Event::Interrupt { agent: main });
    let prompt = must(prompted(&mut engine), "prompt was not judged");
    let held = engine.step(pass(main, Site::PromptSubmit, prompt, None));
    let delivery = must(consult_for(&held, Site::MailDeliver), "mail was not judged");
    assert!(released(&held).is_none());
    engine.step(report_passed(consult, call));
    let sent = engine.step(pass(main, Site::MailDeliver, delivery, None));
    let rows = released(&sent).map(Vec::as_slice).unwrap_or_default();
    assert!(
        rows.iter()
            .any(|row| matches!(row, Released::Result { call: id, outcome }
        if Some(*id) == call && outcome.receipt.record.as_deref() == Some("ledger:spawn")
        && outcome.text.contains("found it") && !outcome.text.contains(UNCHECKED))),
        "{rows:?}"
    );
    assert!(
        rows.iter()
            .any(|row| matches!(row, Released::Note { text, .. }
        if text == "attestation owed")),
        "{rows:?}"
    );
    assert_eq!(engine.report_note(kids[1]), None);
}

#[test]
fn a_verdict_after_dispatch_neither_changes_the_transcript_nor_injects() {
    let mut engine = started();
    let kids = two_at_work(&mut engine);
    let (consult, call) = judged(&mut engine, kids[1]);
    let rows = stop_and_go_on(&mut engine);
    assert!(
        rows.iter()
            .any(|row| matches!(row, Released::Result { outcome, .. }
        if outcome.text.starts_with(UNCHECKED)))
    );
    let late = engine.step(report_passed(consult, call));
    assert!(late.is_empty(), "{late:?}");
    assert_eq!(engine.report_note(kids[1]).as_deref(), Some(UNCHECKED));
    assert!(engine.agents[&AgentId::MAIN].released.is_empty());
}

/// A child's own turn, ended by its response, by its provider or a held
/// request, or by the operator: mail that waits for it goes back.
#[test]
fn however_a_childs_turn_ends_its_waiting_mail_is_returned() {
    for end in ["done", "failed", "stopped"] {
        let (mut engine, child) = session();
        send(&mut engine, child, "waits");
        let mut all = match end {
            "done" => engine.step(Event::ModelDone { agent: child }),
            "failed" => engine.step(Event::ModelFailed {
                agent: child,
                reason: "the provider failed".into(),
            }),
            _ => engine.step(Event::Interrupt { agent: child }),
        };
        while let Some((agent, site, wait, call)) = waits(&all).first().copied() {
            all.retain(|c| !matches!(c, Command::Consult { consult, .. } if *consult == wait));
            all.extend(engine.step(pass(agent, site, wait, call)));
        }
        assert!(returned(&all), "{end}: {all:?}");
        assert_eq!(engine.phase(child), Some(Phase::Idle), "{end}");
    }
}
