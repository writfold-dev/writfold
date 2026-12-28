//! `writfold kb hook <event>`: the Claude Code plugin's hooks.
//!
//! Each hook reads the event's JSON on stdin and never fails the session:
//! every problem (no KB, no Git, unreadable input, an error in a verb)
//! leaves stdout empty, puts one diagnostic line on stderr (which Claude
//! Code shows only in its debug log) and exits 0. Nothing here commits or
//! writes a tracked file; drafts are local ([`crate::draft`]).
//!
//! Every hook resolves the current run for its seat: the event's
//! `session_id` and the work tree of its `cwd` ([`seat`]).
//!
//! - `session-start` prints JSON whose `additionalContext` holds a
//!   behind-remote line, `brief`, `resume` when a current run exists, the
//!   plan position and an inbox (drafts, pending proposals, runs left
//!   without an evaluation), fitted to [`CONTEXT_LIMIT`] characters
//!   (Claude Code caps it at 10,000); after a compaction, only the plan
//!   position ([`start`]).
//! - `user-prompt-submit` (off unless the plugin's `prompt_lookup` option
//!   is a row count) looks up the names of the prompt with `find` and adds
//!   the rows, marked as lookup results, before the first request
//!   ([`prompt`], #477).
//! - `pre-compact` records where the work is (repository, branch, HEAD,
//!   dirty count) in the session's draft and prints plain instructions,
//!   which Claude Code adds to the compaction prompt.
//! - `post-compact` keeps the compaction summary as the draft's body.
//! - `stop` keeps the last assistant message (no Git spawn: it runs every
//!   turn), then, only when a `stop` guard rule exists, may add context
//!   once per session or once per turn ([`crate::guard::stop`]).
//! - `session-end` records the end reason (no Git spawn: the budget is
//!   1.5 s). With no draft yet it makes one for any end but a settled
//!   one, so an interrupt before any stop or cut still leaves a note.
//! - `pre-tool-use` is the optional delivery guard and the guard rules
//!   ([`crate::guard`]): silent unless the KB or the repository configures
//!   them, and then it may print a denial or a question.
//! - `post-tool-use`, after a call the delivery guard routes, reminds the
//!   agent to record the post of the candidate it carried (D19); silent
//!   without a delivery guard.
use crate::draft;
use crate::index::wait::Whole;
use crate::workspace::{GitTool, Workspace, discover_hooked};
use crate::{Request, Verb, time};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::time::Instant;
use writfold_runtime::git::reads::{self, Reads};

pub mod broken;
mod export;
mod inbox;
mod named;
mod position;
pub mod probe;
pub mod prompt;
mod remote;
pub mod selftest_start;
pub mod site;
mod start;
mod subagent;

pub use export::export_session;
pub use start::{BRIEF_BUDGET, CONTEXT_LIMIT, DROP_ORDER, PLAN_BUDGET, Part, RESUME_BUDGET, fit};
use writfold_core::site::Posture;

/// The events at which guard rules decide: each has one wait for the
/// index, all its waits together (#1270, [`crate::index::wait`]).
const GUARDS: [&str; 3] = ["pre-tool-use", "stop", "subagent-stop"];

pub const EVENTS: [&str; 11] = [
    "session-start",
    "user-prompt-submit",
    "pre-tool-use",
    "post-tool-use",
    "post-tool-use-failure",
    "pre-compact",
    "post-compact",
    "stop",
    "subagent-start",
    "subagent-stop",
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

/// Mark `ws` as asked by a hook, and begin the one wait for the index
/// and the time for work that a hook of the guard has ([`GUARDS`]), or
/// the time for its reads of Git that any other has (#1550); they end
/// when the value is dropped.
fn hooked(ws: &mut crate::workspace::Workspace, event: &str) -> (Whole, Reads) {
    ws.hook = true;
    ws.look = crate::workspace::look::SharedLook::for_hook_event(event);
    let guard = GUARDS.contains(&event);
    let reads = match event {
        "session-start" => start::git_time(),
        // No timeout of its own in the plugin, and a host's is short.
        "session-end" => site::work(),
        _ => site::deadline(site::DEADLINE_MS),
    };
    let ends = Instant::now().checked_add(reads).filter(|_| !guard);
    (Whole::begin(guard.then(site::work)), Reads::until(ends))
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
    if probe::is_probe(&input) {
        return probe::answer(event, &input, env, posture);
    }
    let cwd = input
        .get("cwd")
        .and_then(Value::as_str)
        .map_or_else(|| env.cwd.clone(), PathBuf::from);
    let mut ws = match discover_hooked(env.kb.as_deref(), &cwd) {
        Ok(ws) => ws,
        Err(error) => return failed(error.to_string()),
    };
    // A hook has seconds: it builds no index and waits briefly (#1226,
    // #1270). What a guard rule could not read takes the rule's action.
    let _whole = hooked(&mut ws, event);
    // The event's session is the seat's ([`seat`]); without a usable
    // one the seat keeps `$WRITFOLD_SESSION`.
    if let Some(id) =
        crate::workspace::seat::session_id(input.get("session_id").and_then(Value::as_str))
    {
        ws.seat.session = Some(id);
    }
    let now = env.now.unwrap_or_else(time::now);
    if matches!(
        event,
        "session-start"
            | "pre-compact"
            | "post-compact"
            | "stop"
            | "subagent-start"
            | "subagent-stop"
    ) {
        crate::guard::seen::site(&ws, &input, &cwd, event);
    }
    let result = match event {
        "session-start" => {
            let source = input.get("source").and_then(Value::as_str);
            session_mark(&ws, &input, now);
            crate::guard::ledger::cut_at_start(&ws, &input, now, source);
            let line = selftest_start::check(&ws, &input, &cwd, &selftest_start::binary());
            selftest_start::with_line(start::session_start(&ws, &cwd, now, source), line)
        }
        "user-prompt-submit" => prompt::user_prompt_submit(&ws, &input, &cwd, now, prompt::limit()),
        "pre-tool-use" => {
            let out = site::pre_tool_use(&ws, &input, (&cwd, env.home.as_deref()), now, posture);
            let decided = crate::guard::seen::decision_of(&out.stdout);
            crate::guard::seen::mark(&ws, &input, &cwd, ("pre", decided));
            if decided == "pass" {
                crate::guard::after::before(&ws, &input, &cwd, now);
            }
            Ok(out)
        }
        "post-tool-use" => after_call(&ws, &input, &cwd, now),
        "post-tool-use-failure" => failed_call(&ws, &input, &cwd, now),
        "pre-compact" => {
            let noted = crate::guard::ledger::cut_at_compact(&ws, &input, now);
            record(event, &ws, &input, &cwd, now).map(|o| o.noting(noted))
        }
        "subagent-start" => subagent::start(&ws, &input, &cwd, now),
        "subagent-stop" => crate::guard::stop(&ws, &input, &cwd, now),
        "stop" => record(event, &ws, &input, &cwd, now)
            .and_then(|_| crate::guard::stop(&ws, &input, &cwd, now)),
        _ => record(event, &ws, &input, &cwd, now),
    };
    result.unwrap_or_else(quiet)
}

/// The session's mark for `delta --since-mark`; best effort.
fn session_mark(ws: &Workspace, input: &Map<String, Value>, now: i64) {
    if let Some(session) = input.get("session_id").and_then(Value::as_str) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best effort; must not block start"
        )]
        let _ = crate::delta::session_mark(ws, session, now);
    }
}

/// `post-tool-use`: the call's mark and ledger line, the delivery
/// guard's reminder, and the report of the files a shell call wrote.
fn after_call(
    ws: &Workspace,
    input: &Map<String, Value>,
    cwd: &Path,
    now: i64,
) -> Result<HookOutput, String> {
    crate::guard::seen::mark(ws, input, cwd, ("post", ""));
    let noted = crate::guard::ledger::after_call(ws, input, cwd, now);
    let said = crate::guard::after::end(ws, input, cwd, now);
    crate::guard::delivery::post_tool_use(ws, input, cwd, now).map(|o| o.noting(noted).said(&said))
}

/// `post-tool-use-failure`: a failed call is a site, not a load. It leaves
/// its mark and no ledger line, so a failed call meets no `saw:` (#765);
/// the files it wrote are reported all the same.
fn failed_call(
    ws: &Workspace,
    input: &Map<String, Value>,
    cwd: &Path,
    now: i64,
) -> Result<HookOutput, String> {
    crate::guard::seen::mark(ws, input, cwd, ("fail", ""));
    let said = crate::guard::after::end(ws, input, cwd, now);
    Ok(HookOutput::default().said(&said))
}

impl HookOutput {
    /// This output with lines already worded for stderr.
    fn said(mut self, lines: &str) -> Self {
        self.stderr.push_str(lines);
        self
    }

    /// This output with a line on stderr, when there is one.
    fn noting(mut self, line: Option<String>) -> Self {
        if let Some(why) = line {
            self.stderr.push_str(&format!("writfold kb hook: {why}\n"));
        }
        self
    }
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

/// One verb's text: `None` when it gave another answer than exit 0 or 2,
/// an error when it did not run (a busy index among them).
fn verb(
    ws: &Workspace,
    cwd: &Path,
    now: i64,
    verb: Verb,
    budget: usize,
) -> crate::error::Result<Option<String>> {
    let request = Request {
        verb,
        kb: Some(ws.root.clone()),
        cwd: cwd.to_path_buf(),
        budget,
        cursor: None,
        json: false,
        now: Some(now),
        probe: crate::write::no_probe,
        contain: Default::default(),
    };
    let output = crate::run_hook(&request, &ws.look)?;
    Ok(matches!(output.exit, 0 | 2).then_some(output.text))
}

/// [`verb`] with a deadline (#69): `Err(())` when it has not answered in
/// time. The read goes on in a thread the hook then abandons. A hook
/// builds no index ([`crate::run_hook`]), so what it abandons is a read or
/// a refresh, which SQLite rolls back.
fn verb_within(
    ws: &Workspace,
    cwd: &Path,
    now: i64,
    (verb, budget): (Verb, usize),
    deadline: std::time::Duration,
) -> Result<crate::error::Result<Option<String>>, ()> {
    let (ws, cwd) = (ws.clone(), cwd.to_path_buf());
    let (send, answer) = std::sync::mpsc::channel();
    let ends = Some(reads::abandoned(deadline));
    writfold_runtime::threads::spawn(move || {
        let _reads = Reads::until(ends);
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

/// Write the session's checkpoint draft for `event` (`stop`,
/// `pre-compact`, `post-compact`, `session-end`) as the hook would, for a
/// host that runs the event itself (the harness, #467). A draft is never a
/// checkpoint: `kb checkpoint --from-draft` decides.
pub fn draft(
    event: &str,
    ws: &Workspace,
    input: &Map<String, Value>,
    cwd: &Path,
    now: i64,
) -> Result<HookOutput, String> {
    record(event, ws, input, cwd, now)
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
        // A settled end of a session with nothing kept has nothing to
        // record; any other end (an interrupt, an owed stop, a host that
        // gives its own reason) is itself what a later session should
        // find, so it makes the draft.
        _ if existing.is_none() && field("reason") == Some("settled") => {
            return Err("no draft to end".into());
        }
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
    if let Some(run) = crate::declared::applies::current_in(ws) {
        d.insert("run".into(), run.into());
    }
    if let Some(trigger) = field("trigger") {
        d.insert("trigger".into(), trigger.into());
    }
    d.insert(key.into(), value);
    d.insert("updated".into(), stamp.into());
    if crate::write::commit::setting(ws) == crate::write::commit::Setting::EachWrite {
        let rendered = serde_json::to_string_pretty(&d).unwrap_or_default();
        let machine = crate::write::commit::secret::machine_secrets();
        if let Some(hit) = crate::write::commit::secret::check_text(
            &format!("drafts/{session}.json"),
            &rendered,
            &machine,
        ) {
            return Err(format!(
                "refused: {} line {} looks like {}; nothing was written",
                hit.path, hit.line, hit.kind
            ));
        }
    }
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
