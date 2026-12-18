//! A harness call as Core's neutral event (`writfold-event/1`): the form
//! `writfold kb guard check --from-event` reads, so one rule file judges a
//! call the same way under either host. Mapping only (tested).
use crate::core_policy::{CorePolicy, VIA};
use writfold_core::native::receipt::{Cover, saw};
use writfold_harness::tool::{Call, Coverage, Kind, Outcome, Status};
use writfold_kb::guard::event::{Kind as EventKind, SiteEvent};

/// Whether a returned read may stand as a read of its file in the ledger
/// (`native::receipt::saw`: a failed read, or one whose coverage is
/// unknown, never witnesses a `saw:` requirement). Recording happens at
/// the post-tool site, so the result is recorded when this is asked.
pub fn witnesses(outcome: &Outcome) -> bool {
    let cover = match outcome.receipt.coverage {
        Coverage::Whole => Cover::Whole,
        Coverage::Partial { left } => Cover::Partial(usize::try_from(left).unwrap_or(usize::MAX)),
        Coverage::Unknown => Cover::Unknown,
    };
    outcome.status == Status::Ok && saw(cover, true, false)
}

/// The command line a `kb` call stands for, as a shell rule reads it.
pub fn kb_command(subject: &str) -> String {
    format!("writfold kb {}", subject.trim())
}

/// The event for `call` by `agent`, with the lines a read returned.
pub fn of(policy: &CorePolicy, agent: u32, call: &Call, outcome: Option<&Outcome>) -> SiteEvent {
    let mut kind = EventKind::parse(call.kind.event_kind()).unwrap_or(EventKind::Tool);
    // A read that cannot witness is recorded as a plain tool call.
    if kind == EventKind::FileRead && outcome.is_some_and(|done| !witnesses(done)) {
        kind = EventKind::Tool;
    }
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
