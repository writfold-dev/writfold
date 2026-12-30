//! Mail by address (#528): the host's addresses, the operator's word, the
//! mail-deliver site at the request, and bounces.
use super::children::{pass, spawned, wants};
use super::{must, prompted};
use writfold_core::native::budget::Budget;
const ROOT: Budget = Budget {
    fuel: 10,
    granted: 10,
    reserved: 0,
    depth: 2,
    live: 0,
    open: true,
};
use crate::{
    bus::Sender,
    engine::Engine,
    event::{Command, Event, Released, View},
    id::{AgentId, CallId, Consult},
    site::{Site, Verdict},
    tool::{Coverage, Kind, Outcome, Receipt, Status},
    turn::Phase,
};

/// A session with main working and one child, `worker`, in a model turn.
pub(super) fn session() -> (Engine, AgentId) {
    let (mut engine, _) = Engine::new();
    let opening = must(prompted(&mut engine), "the prompt was not judged");
    engine.step(pass(AgentId::MAIN, Site::PromptSubmit, opening, None));
    let child = spawned(&mut engine, AgentId::MAIN, CallId(1));
    (engine, child)
}

pub(super) fn consult_for(commands: &[Command], want: Site) -> Option<Consult> {
    commands.iter().find_map(|command| match command {
        Command::Consult { site, consult, .. } if *site == want => Some(*consult),
        _ => None,
    })
}

pub(super) fn views(commands: &[Command]) -> Vec<&View> {
    (commands.iter())
        .filter_map(|command| match command {
            Command::Show(view) => Some(view),
            _ => None,
        })
        .collect()
}

/// One call by `agent`, judged and recorded, so its next request is
/// assembled: what that last step returned.
pub(super) fn round_trip(engine: &mut Engine, agent: AgentId) -> Vec<Command> {
    let asked = engine.step(wants(agent, "read", Kind::Read, "f"));
    let (judged, call) = asked
        .iter()
        .find_map(|command| match command {
            Command::Consult {
                consult,
                call: Some(call),
                ..
            } => Some((*consult, call.id)),
            _ => None,
        })
        .unwrap_or((Consult(0), CallId(0)));
    engine.step(pass(agent, Site::PreTool, judged, Some(call)));
    let returned = engine.step(Event::ToolReturned {
        call,
        outcome: Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: Status::Ok,
            text: "ok".into(),
            receipt: Receipt {
                record: None,
                source: None,
                coverage: Coverage::Unknown,
                lines: None,
            },
        },
    });
    let recording = must(asked_post(&returned), "the result was not recorded");
    engine.step(Event::Verdict {
        agent,
        site: Site::PostTool,
        consult: recording,
        call: Some(call),
        verdict: Verdict::recorded("ledger:read"),
    })
}

fn asked_post(commands: &[Command]) -> Option<Consult> {
    consult_for(commands, Site::PostTool)
}

pub(super) fn send(engine: &mut Engine, to: AgentId, text: &str) -> Vec<Command> {
    let sent = engine.step(Event::OperatorMail {
        from: Sender::Operator,
        id: None,
        to,
        text: text.into(),
    });
    let judged = must(
        consult_for(&sent, Site::MailSend),
        "the operator's mail was not judged at mail-send",
    );
    engine.step(Event::Verdict {
        agent: to,
        site: Site::MailSend,
        consult: judged,
        call: None,
        verdict: Verdict::pass(),
    })
}

#[test]
fn addresses_are_paths_and_a_second_agent_of_a_name_gets_a_number() {
    let (mut engine, _) = Engine::new();
    let (first, _) = engine.add_agent(
        "rev",
        Some((AgentId::MAIN, CallId(1))),
        ROOT,
        crate::profile::all_acts(),
    );
    let (second, _) = engine.add_agent(
        "rev",
        Some((AgentId::MAIN, CallId(2))),
        ROOT,
        crate::profile::all_acts(),
    );
    let (under, _) = engine.add_agent(
        "rev",
        Some((first, CallId(3))),
        ROOT,
        crate::profile::all_acts(),
    );
    let of = |agent: AgentId| engine.agents.get(&agent).map(|state| state.address.clone());
    assert_eq!(of(AgentId::MAIN).as_deref(), Some("main"));
    assert_eq!(of(first).as_deref(), Some("main/rev"));
    assert_eq!(of(second).as_deref(), Some("main/rev#2"));
    assert_eq!(of(under).as_deref(), Some("main/rev/rev"));
}

#[test]
fn mail_goes_to_the_address_it_names_and_never_by_display_name() {
    let (mut engine, child) = session();
    assert_eq!(
        engine.queue(Sender::Agent(AgentId::MAIN), "main/worker", "hi".into()),
        Ok(())
    );
    assert_eq!(engine.mail.waiting(child), 1);
    for wrong in ["worker", "main/other", "main/worker/x"] {
        let refused = engine.queue(Sender::Agent(AgentId::MAIN), wrong, "x".into());
        assert!(refused.is_err(), "{wrong}");
    }
    assert_eq!(engine.mail.waiting(child), 1);
}

#[test]
fn the_operator_s_mail_is_judged_queued_and_delivered_with_the_next_request() {
    let (mut engine, child) = session();
    let queued = send(&mut engine, child, "also cover TIMEOUT_MS=-1");
    assert!(
        views(&queued).iter().any(|view| matches!(
            view,
            View::MailQueued { from: Sender::Operator, to, .. } if *to == child
        )),
        "{queued:?}"
    );
    assert_eq!(engine.mail.waiting(child), 1);
    // Nothing reaches the child in the middle of its turn.
    assert_eq!(engine.phase(child), Some(Phase::Model));
    // Its next request is held for mail-deliver, which sees the message.
    let held = round_trip(&mut engine, child);
    assert!(
        !held.iter().any(|c| matches!(c, Command::Request { .. })),
        "{held:?}"
    );
    let judged = must(
        consult_for(&held, Site::MailDeliver),
        "mail-deliver was not asked",
    );
    let sent = engine.step(Event::Verdict {
        agent: child,
        site: Site::MailDeliver,
        consult: judged,
        call: None,
        verdict: Verdict::pass(),
    });
    let released = sent.iter().find_map(|command| match command {
        Command::Request { agent, released } if *agent == child => Some(released),
        _ => None,
    });
    assert!(
        released.is_some_and(|rows| rows.iter().any(|row| matches!(
            row,
            Released::Mail { from: Sender::Operator, from_address, text }
                if from_address == "operator" && text == "also cover TIMEOUT_MS=-1"
        ))),
        "{sent:?}"
    );
    assert!(
        views(&sent)
            .iter()
            .any(|view| matches!(view, View::MailDelivered { .. }))
    );
    assert_eq!(engine.mail.waiting(child), 0);
}

#[test]
fn mail_deliver_may_refuse_a_message_and_it_bounces_to_its_sender() {
    let (mut engine, child) = session();
    send(&mut engine, child, "no");
    let held = round_trip(&mut engine, child);
    let judged = must(consult_for(&held, Site::MailDeliver), "not asked");
    let sent = engine.step(Event::Verdict {
        agent: child,
        site: Site::MailDeliver,
        consult: judged,
        call: None,
        verdict: Verdict::deny("a rule says no", "none"),
    });
    assert!(
        views(&sent).iter().any(|view| matches!(
            view,
            View::MailBounced { from: Sender::Operator, reason, .. } if reason == "a rule says no"
        )),
        "{sent:?}"
    );
    // The request still goes, without the mail.
    assert!(sent.iter().any(|command| matches!(
        command,
        Command::Request { released, .. } if !released.iter().any(|row| matches!(row, Released::Mail { .. }))
    )));
}

#[test]
fn an_operator_send_that_mail_send_refuses_queues_nothing() {
    let (mut engine, child) = session();
    let sent = engine.step(Event::OperatorMail {
        from: Sender::Operator,
        id: None,
        to: child,
        text: "x".into(),
    });
    let judged = must(consult_for(&sent, Site::MailSend), "not judged");
    let refused = engine.step(Event::Verdict {
        agent: child,
        site: Site::MailSend,
        consult: judged,
        call: None,
        verdict: Verdict::deny("not today", "none"),
    });
    assert!(
        views(&refused)
            .iter()
            .any(|view| matches!(view, View::MailRefused { .. }))
    );
    assert_eq!(engine.mail.waiting(child), 0);
}

#[test]
fn mail_waiting_when_a_child_ends_bounces_and_later_mail_is_refused() {
    let (mut engine, child) = session();
    send(&mut engine, child, "late");
    assert_eq!(engine.mail.waiting(child), 1);
    let ended = engine.step(Event::Interrupt { agent: child });
    assert!(
        views(&ended).iter().any(|view| matches!(
            view,
            View::MailBounced { from: Sender::Operator, to, .. } if *to == child
        )),
        "{ended:?}"
    );
    assert_eq!(engine.mail.waiting(child), 0);
    // Mail to the finished child is refused, never queued.
    let refused = engine.step(Event::OperatorMail {
        from: Sender::Operator,
        id: None,
        to: child,
        text: "again".into(),
    });
    assert!(
        views(&refused)
            .iter()
            .any(|view| matches!(view, View::MailRefused { .. }))
    );
    let by_address = engine.queue(Sender::Agent(AgentId::MAIN), "main/worker", "x".into());
    assert!(by_address.is_err_and(|why| why.contains("has ended")));
}

#[test]
fn an_agent_s_mail_that_bounces_is_told_to_the_sender() {
    let (mut engine, child) = session();
    // main mails the child, then the child ends with it unread.
    engine
        .queue(Sender::Agent(AgentId::MAIN), "main/worker", "ping".into())
        .ok();
    engine.step(Event::Interrupt { agent: child });
    let notes: Vec<&Released> = (engine.agents.get(&AgentId::MAIN))
        .map(|state| state.released.iter().collect())
        .unwrap_or_default();
    assert!(
        notes.iter().any(|row| matches!(
            row,
            Released::Note { source, text } if source == "mail" && text.contains("main/worker")
        )),
        "{notes:?}"
    );
}

#[test]
fn mail_held_for_delivery_when_a_child_ends_bounces_with_waiting_mail() {
    let (mut engine, child) = session();
    send(&mut engine, child, "held-one");
    let held = round_trip(&mut engine, child);
    assert!(consult_for(&held, Site::MailDeliver).is_some(), "{held:?}");
    // A second message arrives while the first is still held for mail-deliver.
    send(&mut engine, child, "waiting-two");
    let ended = engine.step(Event::Interrupt { agent: child });
    let bounced: Vec<&str> = views(&ended)
        .into_iter()
        .filter_map(|view| match view {
            View::MailBounced { to, text, .. } if *to == child => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(bounced, vec!["held-one", "waiting-two"]);
    assert_eq!(engine.mail.waiting(child), 0);
}

#[test]
fn close_box_drains_held_and_waiting_in_order() {
    let (mut engine, child) = session();
    send(&mut engine, child, "held-one");
    let held = round_trip(&mut engine, child);
    assert!(consult_for(&held, Site::MailDeliver).is_some(), "{held:?}");
    send(&mut engine, child, "waiting-two");
    let mut out = Vec::new();
    engine.close_box(child, &mut out);
    let bounced: Vec<&str> = views(&out)
        .into_iter()
        .filter_map(|view| match view {
            View::MailBounced { to, text, .. } if *to == child => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(bounced, vec!["held-one", "waiting-two"]);
    assert_eq!(engine.mail.waiting(child), 0);
}

#[test]
fn hold_mail_does_not_overwrite_held_batch() {
    let (mut engine, child) = session();
    send(&mut engine, child, "first");
    let _ = round_trip(&mut engine, child);
    let mut out = Vec::new();
    engine.hold_mail(child, Vec::new(), Vec::new(), &mut out);
    assert!(out.is_empty(), "{out:?}");
    let ended = engine.step(Event::Interrupt { agent: child });
    assert!(
        views(&ended).iter().any(|view| matches!(
            view,
            View::MailBounced { to, text, .. } if *to == child && text == "first"
        )),
        "{ended:?}"
    );
}
