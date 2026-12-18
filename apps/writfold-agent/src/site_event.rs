//! A harness call as Core's neutral event (`writfold-event/1`): the form
//! `writfold kb guard check --from-event` reads, so one rule file judges a
//! call the same way under either host. Mapping only (tested).
use crate::core_policy::{CorePolicy, VIA};
use writfold_harness::tool::{Call, Kind, Outcome};
use writfold_kb::guard::event::{Kind as EventKind, SiteEvent};

/// The command line a `kb` call stands for, as a shell rule reads it.
pub fn kb_command(subject: &str) -> String {
    format!("writfold kb {}", subject.trim())
}

/// The event for `call` by `agent`, with the lines a read returned.
pub fn of(policy: &CorePolicy, agent: u32, call: &Call, outcome: Option<&Outcome>) -> SiteEvent {
    let kind = EventKind::parse(call.kind.event_kind()).unwrap_or(EventKind::Tool);
    let mut event = SiteEvent::new(kind, VIA);
    if outcome.is_some() {
        event.event = "post-tool";
    }
    event.tool = call.tool.clone();
    event.subject = Some(match call.kind {
        Kind::Kb => kb_command(&call.subject),
        _ => call.subject.clone(),
    });
    event.session = Some(policy.session.clone());
    event.cwd = Some(policy.cwd.display().to_string());
    if agent != 0 {
        event.actor = format!("agent-{agent}");
        event.actor_type = Some("worker".to_owned());
    }
    event.lines = outcome.and_then(|done| done.receipt.lines);
    event
}
