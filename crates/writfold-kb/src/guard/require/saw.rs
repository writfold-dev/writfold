//! `saw:<kind>:<pattern>` (#186): the session's ledger read once, and each
//! requirement's fact from the proved `saw_fact` over it. Every text says
//! what the harness reported, never what the agent read.
use super::Owed;
use crate::guard::event::Kind;
use crate::guard::ledger::{self, State};
use crate::guard::rules::{By, SawQual, Since};
use crate::guard::witness::{self, Ask, Witness};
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
    /// The actor's type: the harness's `agent_type`, else `main` for a
    /// call with no `agent_id`; `None` when a subagent's type is not told.
    pub actor_type: Option<String>,
    /// `None`: every kind.
    pub reports: Option<Vec<Kind>>,
    /// Whether the harness tells how much of a file a read returned
    /// (#371): Claude Code's own event does.
    pub read_lines: bool,
    /// Why the caller's shell counts as an agent host's (#745), or none.
    /// Only `guard check` tells.
    pub shell: Option<String>,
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
        let actor = text("agent_id");
        let actor_type = text("agent_type").or_else(|| actor.is_none().then(|| "main".to_owned()));
        Who {
            session: text("session_id"),
            actor: actor.unwrap_or_else(|| "main".to_owned()),
            actor_type,
            reports,
            read_lines: input
                .get(crate::guard::event::READ_LINES)
                .and_then(Value::as_bool)
                .unwrap_or(true),
            shell: input
                .get(crate::guard::event::AGENT_SHELL)
                .and_then(Value::as_str)
                .map(str::to_owned),
        }
    }

    /// No call: a session from the seat, if any, as the main conversation.
    pub fn seat(ws: &Workspace) -> Self {
        Who {
            session: ws.seat.session.clone(),
            actor: "main".to_owned(),
            actor_type: Some("main".to_owned()),
            reports: None,
            read_lines: true,
            shell: None,
        }
    }
}

/// The ledger as read for one call.
pub(super) struct Seen {
    pub(super) who: Who,
    read: Option<ledger::Read>,
    /// Where the call was judged: definitions are looked up from here.
    pub(super) cwd: std::path::PathBuf,
    pub(super) kb: std::path::PathBuf,
}

impl Seen {
    pub(super) fn read(ws: &Workspace, who: &Who, cwd: std::path::PathBuf) -> Self {
        let read = who
            .session
            .as_deref()
            .and_then(|s| ledger::path(ws, s))
            .map(|p| ledger::read(&p));
        Seen {
            who: who.clone(),
            read,
            cwd,
            kb: ws.root.clone(),
        }
    }
}

impl Seen {
    /// Whether the reporting harness shows every one of these kinds.
    pub(super) fn reports(&self, kinds: &[Kind]) -> bool {
        self.who
            .reports
            .as_ref()
            .is_none_or(|r| kinds.iter().all(|k| r.contains(k)))
    }

    /// The ledger as read, when a session is known.
    pub(super) fn ledger(&self) -> Option<&ledger::Read> {
        self.read.as_ref()
    }
}

/// What the requirement asks for, and the call that would meet it.
pub(super) fn wording(kind: Kind, qual: SawQual, pattern: &str) -> (String, String) {
    if qual == SawQual::Whole {
        return (
            format!("a whole read of {pattern}"),
            format!("read {pattern} through the harness's read tool without a range"),
        );
    }
    if qual == SawQual::Ok && kind == Kind::Shell {
        return (
            format!("a passing shell command `{pattern}` (exit 0)"),
            format!("run `{pattern}` and have it exit 0"),
        );
    }
    match kind {
        Kind::Skill => (
            format!("a load of the skill {pattern}"),
            format!("load the skill {pattern} through the harness's skill tool"),
        ),
        Kind::FileRead => (
            format!("a read of {pattern}"),
            format!("read {pattern} through the harness's read tool"),
        ),
        Kind::Spawn => (
            format!("a spawn of a {pattern} agent"),
            format!("spawn a {pattern} agent through the harness's agent tool"),
        ),
        Kind::Tool => (
            format!("a call of the tool {pattern}"),
            format!("call the tool {pattern}"),
        ),
        Kind::Shell | Kind::FileWrite => (
            format!("a shell command `{pattern}`"),
            format!("run `{pattern}`"),
        ),
    }
}

/// Where the ledger was looked, as a refusal says it.
pub(super) fn looked(since: Since, by: By, actor: &str) -> String {
    let who = match by {
        By::Actor => format!("by {actor}"),
        By::Session => "by anyone in the session".to_owned(),
    };
    match since {
        Since::Cut => format!("{who} since the context was last cut"),
        Since::Session => format!("{who} in this session"),
    }
}

/// The ledger's state for the kernel, and why it cannot tell when it
/// cannot. A whole read under a harness that reports no extent is not
/// reported, as a kind the harness does not show (#371).
pub(super) fn state(seen: &Seen, (kind, whole): (Kind, bool), what: &str) -> (Ledger, String) {
    let reported = seen.who.reports.as_ref().is_none_or(|r| r.contains(&kind));
    if reported && whole && !seen.who.read_lines {
        return (
            Ledger::Unreported,
            format!(
                "cannot tell whether the harness reported {what}: it does not report how much of a file a read returned"
            ),
        );
    }
    match (&seen.read, reported) {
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
    }
}

/// One `saw:` requirement's fact and, when it is not met, what is owed.
pub(super) fn fact(
    seen: Option<&Seen>,
    (kind, qual): (Kind, SawQual),
    pattern: &str,
    (since, by): (Since, By),
) -> Owed {
    let whole = qual == SawQual::Whole;
    let ok = qual == SawQual::Ok;
    let (what, next) = wording(kind, qual, pattern);
    let Some(seen) = seen else {
        return Owed::of(Fact::Unknown, "the session ledger was not read".into());
    };
    if kind == Kind::Skill
        && !whole
        && let Some(owed) = super::load::owed(seen, pattern, (since, by))
    {
        return owed;
    }
    let (ledger, why) = state(seen, (kind, whole), &what);
    let partial = matches!(ledger, Ledger::Partial);
    let unreadable = matches!(ledger, Ledger::Unreadable);
    let unreported = matches!(ledger, Ledger::Unreported);
    let ask = Ask {
        kind,
        pattern,
        since,
        by,
        actor: &seen.who.actor,
        whole,
        ok,
    };
    let found = match (&seen.read, unreported) {
        (Some(read), false) => witness::find(&read.lines, &ask, &witness::digest_now),
        _ => Witness::None,
    };
    let fact = saw_fact(ledger, found == Witness::Current);
    let at = looked(since, by, &seen.who.actor);
    let text = match (fact, (partial, unreadable), found) {
        (Fact::Unmet, _, Witness::Stale(path)) => format!(
            "the harness reported a read of {path} {at}, but the file has changed since; next: {next}"
        ),
        (Fact::Unmet, _, Witness::Part { path, reach, total }) => format!(
            "the harness reported reads of {path} {at} that reach line {reach} of {total}, not the whole file; next: read {path} through the harness's read tool from line {}",
            reach.saturating_add(1)
        ),
        (Fact::Unmet, _, Witness::Untold(path)) => format!(
            "the harness reported a read of {path} {at} without saying how much it returned; next: {next}"
        ),
        (Fact::Unmet, _, Witness::Looked(path)) => format!(
            "saw:file.read:{pattern} is not met: {path} was looked at, and a look is not a read. Nothing the agent can do meets this for a picture: narrow the rule's glob, or set the rule to mode = \"audit\"."
        ),
        (Fact::Unmet, _, Witness::FailedShell(code)) => format!(
            "the harness reported `{pattern}` {at}, but it exited {code} (saw:shell.ok: requires exit 0); next: {next}"
        ),
        (Fact::Unmet, _, Witness::UnrecordedExit) => format!(
            "the harness reported `{pattern}` {at} without an exit status (saw:shell.ok: requires exit 0); next: {next}"
        ),
        (Fact::Unmet, _, _) => format!("the harness has not reported {what} {at}; next: {next}"),
        (_, (true, _), _) => format!(
            "cannot tell whether the harness reported {what}: the session ledger is partial ({why}); next: {next}"
        ),
        (_, (_, true), _) => format!(
            "cannot tell whether the harness reported {what}: cannot read the session ledger ({why})"
        ),
        _ => why,
    };
    Owed::of(fact, text)
}
