//! `writfold kb hook <event>`: the Claude Code plugin's hooks.
//!
//! Each hook reads the event's JSON on stdin and never fails the session:
//! every problem (no KB, no Git, unreadable input, an error in a verb)
//! leaves stdout empty, puts one diagnostic line on stderr (which Claude
//! Code shows only in its debug log) and exits 0. Nothing here commits or
//! writes a tracked file; drafts are local ([`crate::draft`]).
//!
//! Every hook resolves the current run for its seat: the event's
//! `session_id` and the work tree of its `cwd` ([`crate::seat`]).
//!
//! - `session-start` prints JSON whose `additionalContext` holds a
//!   behind-remote line, `brief`, `resume` when a current run exists, the
//!   plan position and an inbox (drafts, pending proposals, runs left
//!   without an evaluation), fitted to [`CONTEXT_LIMIT`] characters
//!   (Claude Code caps it at 10,000); after a compaction, only the plan
//!   position ([`start`]).
//! - `pre-compact` records where the work is (repository, branch, HEAD,
//!   dirty count) in the session's draft and prints plain instructions,
//!   which Claude Code adds to the compaction prompt.
//! - `post-compact` keeps the compaction summary as the draft's body.
//! - `stop` keeps the last assistant message (no Git spawn: it runs every
//!   turn), then, only when a `stop` guard rule exists, may add context
//!   once per session or once per turn ([`crate::guard::stop`]).
//! - `session-end` records the end reason (no Git spawn: the budget is
//!   1.5 s).
//! - `pre-tool-use` is the optional delivery guard and the guard rules
//!   ([`crate::guard`]): silent unless the KB or the repository configures
//!   them, and then it may print a denial or a question.
//! - `post-tool-use`, after a call the delivery guard routes, reminds the
//!   agent to record the post of the candidate it carried (D19); silent
//!   without a delivery guard.
use crate::draft;
use crate::workspace::{GitTool, Workspace, discover};
use crate::{Request, Verb, runs, time};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

pub mod broken;
mod export;
mod inbox;
mod named;
mod position;
mod remote;
pub mod site;
mod start;

pub use export::export_session;
pub use start::{BRIEF_BUDGET, CONTEXT_LIMIT, DROP_ORDER, PLAN_BUDGET, Part, RESUME_BUDGET, fit};
use writfold_core::site::Posture;

pub const EVENTS: [&str; 7] = [
    "session-start",
    "pre-tool-use",
    "post-tool-use",
    "pre-compact",
    "post-compact",
    "stop",
    "session-end",
];

/// Where the hook runs: the KB override (the plugin's `kb_root` option),
/// the process working directory (used when the input has no `cwd`), and
/// a fixed clock for tests, and the home directory.
#[derive(Clone, Debug, Default)]
pub struct HookEnv {
    pub kb: Option<PathBuf>,
    pub cwd: PathBuf,
    pub now: Option<i64>,
    /// `HOME`, for the command reader's `~` and `$HOME`; `None` when
    /// unknown (nothing is expanded then).
    pub home: Option<PathBuf>,
}

/// What to print. The exit code is always 0.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HookOutput {
    pub stdout: String,
    pub stderr: String,
}

fn quiet(why: impl Into<String>) -> HookOutput {
    HookOutput {
        stdout: String::new(),
        stderr: format!("writfold kb hook: {}\n", why.into()),
    }
}

/// Run one hook over its stdin text (posture `open`).
pub fn run(event: &str, input: &str, env: &HookEnv) -> HookOutput {
    run_with(event, input, env, Posture::Open)
}

/// Run one hook under the registration's posture (`--posture`, #184):
/// under `ask` or `deny`, a pre-tool-use event that cannot be read or has
/// no KB gets the posture's decision ([`site::undecided`]).
pub fn run_with(event: &str, input: &str, env: &HookEnv, posture: Posture) -> HookOutput {
    if !EVENTS.contains(&event) {
        return quiet(format!("unknown event {event:?}"));
    }
    let failed = |why: String| match event {
        "pre-tool-use" => site::undecided(posture, why),
        _ => quiet(why),
    };
    let Ok(Value::Object(input)) = serde_json::from_str::<Value>(input) else {
        return failed("stdin is not a JSON object".into());
    };
    let named = input.get("hook_event_name").and_then(Value::as_str);
    if named.is_some_and(|n| camel(event) != n) {
        return failed(format!("{event} was given a {named:?} event"));
    }
    let cwd = input
        .get("cwd")
        .and_then(Value::as_str)
        .map_or_else(|| env.cwd.clone(), PathBuf::from);
    let mut ws = match discover(env.kb.as_deref(), &cwd) {
        Ok(ws) => ws,
        Err(error) => return failed(error.to_string()),
    };
    // The event's session is the seat's ([`crate::seat`]); without a usable
    // one the seat keeps `$WRITFOLD_SESSION`.
    if let Some(id) = crate::seat::session_id(input.get("session_id").and_then(Value::as_str)) {
        ws.seat.session = Some(id);
    }
    let now = env.now.unwrap_or_else(time::now);
    let result = match event {
        "session-start" => {
            let source = input.get("source").and_then(Value::as_str);
            // The session's mark for `delta --since-mark`; best effort.
            if let Some(session) = input.get("session_id").and_then(Value::as_str) {
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "best effort; must not block start"
                )]
                let _ = crate::delta::session_mark(&ws, session, now);
            }
            if let (Some(why @ ("compact" | "clear")), Some(session)) =
                (source, input.get("session_id").and_then(Value::as_str))
            {
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "best effort; must not block start"
                )]
                let _ =
                    crate::guard::ledger::cut_session(&ws, session, now, why, "hook:claude-code");
            }
            start::session_start(&ws, &cwd, now, source)
        }
        "pre-tool-use" => Ok(site::pre_tool_use(
            &ws,
            &input,
            (&cwd, env.home.as_deref()),
            now,
            posture,
        )),
        "post-tool-use" => {
            let event = crate::guard::binding::Binding::claude_code().read(&input, "hook");
            let noted = crate::guard::ledger::record(&ws, &event, &cwd, now, "hook:claude-code");
            crate::guard::delivery::post_tool_use(&ws, &input, &cwd, now).map(|mut out| {
                if let Err(why) = noted {
                    out.stderr.push_str(&format!("writfold kb hook: {why}\n"));
                }
                out
            })
        }
        "pre-compact" => {
            let session = input.get("session_id").and_then(Value::as_str);
            let via = "hook:claude-code";
            let cut =
                session.map(|s| crate::guard::ledger::cut_session(&ws, s, now, "compact", via));
            record(event, &ws, &input, &cwd, now).map(|mut out| {
                if let Some(Err(why)) = cut {
                    out.stderr.push_str(&format!("writfold kb hook: {why}\n"));
                }
                out
            })
        }
        "stop" => record(event, &ws, &input, &cwd, now)
            .and_then(|_| crate::guard::stop(&ws, &input, &cwd, now)),
        _ => record(event, &ws, &input, &cwd, now),
    };
    result.unwrap_or_else(quiet)
}

/// `session-start` → `SessionStart`.
fn camel(event: &str) -> String {
    event
        .split('-')
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_ascii_uppercase().to_string() + chars.as_str()
            })
        })
        .collect()
}

fn state(ws: &Workspace) -> Result<PathBuf, String> {
    ws.repo
        .as_ref()
        .map(|repo| repo.git_dir.join("writfold"))
        .ok_or_else(|| "the KB is not under Git; drafts need its Git directory".into())
}

/// One verb's text, if it answered (exit 0 or 2).
fn verb(ws: &Workspace, cwd: &Path, now: i64, verb: Verb, budget: usize) -> Option<String> {
    let request = Request {
        verb,
        kb: Some(ws.root.clone()),
        cwd: cwd.to_path_buf(),
        budget,
        cursor: None,
        json: false,
        now: Some(now),
        probe: crate::write::no_probe,
    };
    crate::run(&request)
        .ok()
        .filter(|output| matches!(output.exit, 0 | 2))
        .map(|output| output.text)
}

/// [`verb`] with a deadline (#69): `Err(())` when it has not answered in
/// time. The read goes on in a thread the hook then abandons; when the
/// process exits, an index build it started is dropped unpublished (a
/// build publishes by rename) and its temporary file is swept later.
fn verb_within(
    ws: &Workspace,
    cwd: &Path,
    now: i64,
    (verb, budget): (Verb, usize),
    deadline: std::time::Duration,
) -> Result<Option<String>, ()> {
    let (ws, cwd) = (ws.clone(), cwd.to_path_buf());
    let (send, answer) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // The receiver is gone once the deadline passed; the late answer is
        // dropped on purpose (#69).
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a send after the deadline has no reader, by design"
        )]
        let _ = send.send(self::verb(&ws, &cwd, now, verb, budget));
    });
    // A timeout and a dead worker both mean no brief within the deadline.
    answer.recv_timeout(deadline).map_err(drop)
}

/// `draft <session> <updated> [run=<id>] <first line>`.
pub fn draft_line(session: &str, d: &Map<String, Value>) -> String {
    let mut line = format!(
        "draft {session} {}",
        draft::text(d, "updated").unwrap_or_default()
    );
    if let Some(run) = draft::text(d, "run") {
        line.push_str(&format!(" run={run}"));
    }
    let first = draft::body(d)
        .and_then(|b| b.lines().find(|l| !l.trim().is_empty()).map(str::to_owned))
        .unwrap_or_else(|| "(no text yet)".into());
    let first: String = first.trim().chars().take(120).collect();
    format!("{line} {first}\n")
}

/// At most `limit` characters, cut at a line break, with a closing note.
pub fn cap(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let marker = "[… cut to fit the session-start limit; run the verbs above for the rest]\n";
    let keep = limit.saturating_sub(marker.chars().count());
    let cut = text.char_indices().nth(keep).map_or(text.len(), |(i, _)| i);
    let head = &text[..cut];
    let head = head.rfind('\n').map_or(head, |at| &head[..=at]);
    format!("{head}{marker}")
}

/// The draft-writing events.
fn record(
    event: &str,
    ws: &Workspace,
    input: &Map<String, Value>,
    cwd: &Path,
    now: i64,
) -> Result<HookOutput, String> {
    let local = state(ws)?;
    let session = input
        .get("session_id")
        .and_then(Value::as_str)
        .filter(|s| draft::valid_session(s))
        .ok_or("no usable session_id in the input")?;
    let field = |key: &str| {
        input
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    let existing = draft::load(&local, session).map_err(|e| e.to_string())?;
    let (key, value) = match event {
        "pre-compact" => ("place", place(cwd)?),
        "post-compact" => match field("compact_summary") {
            Some(text) => (
                "summary",
                Value::String(draft::clip(draft::summary_block(text))),
            ),
            None => return Err("no compact_summary".into()),
        },
        "stop" => match field("last_assistant_message") {
            Some(text) => ("last_message", Value::String(draft::clip(text))),
            None => return Err("no last_assistant_message".into()),
        },
        _ if existing.is_none() => return Err("no draft to end".into()),
        _ => (
            "ended",
            Value::String(field("reason").unwrap_or("other").into()),
        ),
    };
    let stamp = time::stamp(now);
    let mut d = existing.unwrap_or_else(|| {
        let mut d = Map::new();
        d.insert("schema".into(), draft::SCHEMA.into());
        d.insert("session".into(), session.into());
        d.insert("created".into(), stamp.clone().into());
        d.insert("cwd".into(), cwd.to_string_lossy().into_owned().into());
        d
    });
    if let Some(run) = runs::current_in(ws) {
        d.insert("run".into(), run.into());
    }
    if let Some(trigger) = field("trigger") {
        d.insert("trigger".into(), trigger.into());
    }
    d.insert(key.into(), value);
    d.insert("updated".into(), stamp.into());
    draft::save(&local, session, &d).map_err(|e| e.to_string())?;
    let stdout = if event == "pre-compact" {
        instructions(session)
    } else {
        String::new()
    };
    Ok(HookOutput {
        stdout,
        stderr: String::new(),
    })
}

/// The repository facts of `cwd`, as a JSON object (empty outside one).
fn place(cwd: &Path) -> Result<Value, String> {
    let tool = GitTool::locate().map_err(|e| e.to_string())?;
    let git = tool.admit().map_err(|e| e.to_string())?;
    let mut map = Map::new();
    if let Some(found) = crate::write::run::observe_place(&git, cwd).map_err(|e| e.to_string())? {
        for (key, value) in found.fields {
            map.insert(
                if key == "base" { "head" } else { key }.into(),
                value.into(),
            );
        }
        map.insert("dirty".into(), found.dirty.into());
    }
    Ok(Value::Object(map))
}

/// What `pre-compact` asks the compaction summary to keep.
pub fn instructions(session: &str) -> String {
    format!(
        "Writfold keeps this summary as a local checkpoint draft for session {session}; \
         it is committed to the project KB only if someone confirms it with \
         `writfold kb checkpoint --from-draft {session}`. So that it can stand as a \
         checkpoint, keep: the task and its goal; each decision made, with its reason; \
         what was tried and failed; open questions; the exact next step; and the files, \
         commits and KB record IDs involved.\n"
    )
}
