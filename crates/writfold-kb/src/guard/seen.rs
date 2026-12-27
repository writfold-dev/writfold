//! Which tools a guard hook saw (#477). Under Claude Code the PreToolUse
//! matcher names the tools a guard is shown; a tool the matcher leaves out
//! is used unjudged. PostToolUse is registered for every tool, so a tool
//! that appears after a call but never before one is a tool no guard saw.
//!
//! `<KB Git directory>/writfold/seen/<session>.seen`, local and never
//! committed, one line per hook event, appended with one `write`:
//! `site <event>`, `pre <tool> <decision> [call]`, `post <tool> [call]` and
//! `fail <tool> [call]` (RFC 2026-12-19-site-census, sites-whole; the call is
//! the host's id, #765). Nothing but the
//! tool's name is kept. Written only where guard rules apply (a KB without
//! them is not slowed down). [`unseen`] is what `kb check` reports of tools,
//! [`super::census`] of the sites that left no mark.
use crate::workspace::Workspace;
use serde_json::{Map, Value};
use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// The directory of marks, under `<KB Git directory>/writfold/` (not the
/// ledgers' own: a session with no `saw:` rule has no ledger).
pub const DIR: &str = "seen";

/// The most of the file that is read.
const CAP: u64 = 4 * 1024 * 1024;

pub(super) fn path(ws: &Workspace, session: &str) -> Option<PathBuf> {
    let id = crate::workspace::seat::session_id(Some(session))?;
    ws.repo.as_ref().map(|r| {
        r.git_dir
            .join("writfold")
            .join(DIR)
            .join(format!("{id}.seen"))
    })
}

/// Note one call of `phase` (`pre` or `post`) in the event's session, with
/// `tail` after the tool (the decision of a `pre`); best effort, never a
/// reason to change a decision.
pub fn mark(ws: &Workspace, input: &Map<String, Value>, cwd: &Path, phase: (&str, &str)) {
    let text = |k: &str| input.get(k).and_then(Value::as_str);
    let Some(tool) = text("tool_name") else {
        return;
    };
    let tool: String = tool
        .chars()
        .filter(|c| !c.is_whitespace())
        .take(120)
        .collect();
    let tail = match phase.1.is_empty() {
        true => String::new(),
        false => format!(" {}", phase.1),
    };
    // The host's id for the call, where it gives one: a `post` or `fail`
    // mark then names the `pre` mark of the same call (#765).
    let call: String = text("tool_use_id")
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .take(80)
        .collect();
    let call = match call.is_empty() {
        true => String::new(),
        false => format!(" {call}"),
    };
    append(ws, input, cwd, &format!("{} {tool}{tail}{call}", phase.0));
}

/// Note that a hook `event` (`session-start`, `pre-compact`, ...) ran.
pub fn site(ws: &Workspace, input: &Map<String, Value>, cwd: &Path, event: &str) {
    append(ws, input, cwd, &format!("site {event}"));
}

/// Note a line the census reads (`site selftest whole`), best effort.
pub fn note(ws: &Workspace, input: &Map<String, Value>, cwd: &Path, line: &str) {
    append(ws, input, cwd, line);
}

/// The decision a `pre-tool-use` answer carried: `deny`, `ask` or `pass`.
pub fn decision_of(stdout: &str) -> &'static str {
    let value: Value = serde_json::from_str(stdout).unwrap_or(Value::Null);
    match value["hookSpecificOutput"]["permissionDecision"].as_str() {
        Some("deny") => "deny",
        Some("ask") => "ask",
        _ => "pass",
    }
}

fn append(ws: &Workspace, input: &Map<String, Value>, cwd: &Path, line: &str) {
    let Some(session) = input.get("session_id").and_then(Value::as_str) else {
        return;
    };
    let Some(file) = path(ws, session) else {
        return;
    };
    let (rules, problems) = super::rules::all(&ws.root, cwd);
    if rules.is_empty() && problems.is_empty() {
        return;
    }
    if let Some(dir) = file.parent()
        && std::fs::create_dir_all(dir).is_err()
    {
        return;
    }
    let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(&file)
    else {
        return;
    };
    #[expect(
        clippy::let_underscore_must_use,
        reason = "best effort; a lost mark only hides a gap, it never decides"
    )]
    let _ = f.write_all(format!("{line}\n").as_bytes());
}

/// The tools the session used that no guard hook saw before the call,
/// sorted; `None` when nothing was noted for the session.
pub fn unseen(ws: &Workspace, session: &str) -> Option<Vec<String>> {
    use std::io::Read as _;
    let mut text = String::new();
    crate::files::open(path(ws, session)?)
        .ok()?
        .take(CAP)
        .read_to_string(&mut text)
        .ok()?;
    let (mut pre, mut post) = (Vec::new(), Vec::new());
    for line in text.lines() {
        match line.split_once(' ') {
            Some(("pre", rest)) => pre.push(rest.split(' ').next().unwrap_or("")),
            Some(("post", rest)) => post.push(rest.split(' ').next().unwrap_or("")),
            _ => {}
        }
    }
    let mut out: Vec<String> = post
        .into_iter()
        .filter(|t| !pre.contains(t))
        .map(str::to_owned)
        .collect();
    out.sort();
    out.dedup();
    Some(out)
}

/// The IDs of the calls the session's marks say a `pre-tool-use` site let
/// through (`pre <tool> pass <call>`); `None` when no marks were kept.
pub fn passed_calls(ws: &Workspace, session: &str) -> Option<Vec<String>> {
    use std::io::Read as _;
    let mut text = String::new();
    crate::files::open(path(ws, session)?)
        .ok()?
        .take(CAP)
        .read_to_string(&mut text)
        .ok()?;
    Some(
        text.lines()
            .filter_map(|l| {
                let mut w = l.split(' ');
                match (w.next(), w.next(), w.next(), w.next()) {
                    (Some("pre"), Some(_), Some("pass"), Some(call)) => Some(call.to_owned()),
                    _ => None,
                }
            })
            .collect(),
    )
}
