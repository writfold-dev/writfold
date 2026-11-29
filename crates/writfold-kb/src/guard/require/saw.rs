//! `saw:<kind>:<pattern>` (#186): the session's ledger read once, and each
//! requirement's fact from the proved `saw_fact` over it. Every text says
//! what the harness reported, never what the agent read.
use super::Owed;
use crate::guard::event::Kind;
use crate::guard::ledger::{self, State};
use crate::workspace::Workspace;
use serde_json::{Map, Value};
use writfold_core::guard::Fact;
use writfold_core::guard::require::{Ledger, saw_fact};

/// The canonical map's key for the kinds the reporting harness shows a
/// hook; absent for Claude Code's own event, which shows every kind.
pub const REPORTS: &str = "writfold_reports";

/// Whose call is judged: the session, the actor, and what the harness
/// that reported it can report.
#[derive(Clone, Debug)]
pub struct Who {
    pub session: Option<String>,
    pub actor: String,
    /// `None`: every kind.
    pub reports: Option<Vec<Kind>>,
}

impl Who {
    /// The call's session and actor, from the canonical map (Claude Code's
    /// `agent_id` on a subagent's calls; `main` otherwise).
    pub fn of(input: &Map<String, Value>) -> Self {
        let text = |key: &str| input.get(key).and_then(Value::as_str).map(str::to_owned);
        let reports = input.get(REPORTS).and_then(Value::as_array).map(|kinds| {
            kinds
                .iter()
                .filter_map(|k| k.as_str().and_then(Kind::parse))
                .collect()
        });
        Who {
            session: text("session_id"),
            actor: text("agent_id").unwrap_or_else(|| "main".to_owned()),
            reports,
        }
    }

    /// No call: a session from the seat, if any, as the main conversation.
    pub fn seat(ws: &Workspace) -> Self {
        Who {
            session: ws.seat.session.clone(),
            actor: "main".to_owned(),
            reports: None,
        }
    }
}

/// The ledger as read for one call.
pub(super) struct Seen {
    who: Who,
    read: Option<ledger::Read>,
}

impl Seen {
    pub(super) fn read(ws: &Workspace, who: &Who) -> Self {
        let read = who
            .session
            .as_deref()
            .and_then(|s| ledger::path(ws, s))
            .map(|p| ledger::read(&p));
        Seen {
            who: who.clone(),
            read,
        }
    }
}

/// What the requirement asks for, and the call that would meet it.
fn wording(kind: Kind, pattern: &str) -> (String, String) {
    match kind {
        Kind::Skill => (
            format!("a load of the skill {pattern}"),
            format!("load the skill {pattern} through the harness's skill tool"),
        ),
        _ => (
            format!("a shell command `{pattern}`"),
            format!("run `{pattern}`"),
        ),
    }
}

/// One `saw:` requirement's fact and, when it is not met, what is owed.
pub(super) fn fact(seen: Option<&Seen>, kind: Kind, pattern: &str) -> Owed {
    let (what, next) = wording(kind, pattern);
    let Some(seen) = seen else {
        return Owed::of(Fact::Unknown, "the session ledger was not read".into());
    };
    let reported = seen.who.reports.as_ref().is_none_or(|r| r.contains(&kind));
    let (ledger, why) = match (&seen.read, reported) {
        (_, false) => (
            Ledger::Unreported,
            format!(
                "cannot tell whether the harness reported {what}: it does not report {} events",
                kind.name()
            ),
        ),
        (None, true) => (
            Ledger::None,
            format!("cannot tell whether the harness reported {what}: no session is known"),
        ),
        (Some(read), true) => match &read.state {
            State::Whole => (Ledger::Whole, String::new()),
            State::Partial(why) => (Ledger::Partial, why.clone()),
            State::Unreadable(why) => (Ledger::Unreadable, why.clone()),
        },
    };
    let current = seen
        .read
        .as_ref()
        .is_some_and(|r| ledger::witness(&r.lines, kind, pattern, &seen.who.actor));
    let partial = matches!(ledger, Ledger::Partial);
    let unreadable = matches!(ledger, Ledger::Unreadable);
    let fact = saw_fact(ledger, current && reported);
    let text = match (fact, partial, unreadable) {
        (Fact::Unmet, _, _) => format!(
            "the harness has not reported {what} by {} since the context was last cut; next: {next}",
            seen.who.actor
        ),
        (_, true, _) => format!(
            "cannot tell whether the harness reported {what}: the session ledger is partial ({why}); next: {next}"
        ),
        (_, _, true) => format!(
            "cannot tell whether the harness reported {what}: cannot read the session ledger ({why})"
        ),
        _ => why,
    };
    Owed::of(fact, text)
}
