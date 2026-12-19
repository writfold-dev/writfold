//! Which tools a guard hook saw (#477). Under Claude Code the PreToolUse
//! matcher names the tools a guard is shown; a tool the matcher leaves out
//! is used unjudged. PostToolUse is registered for every tool, so a tool
//! that appears after a call but never before one is a tool no guard saw.
//!
//! `<KB Git directory>/writfold/seen/<session>.seen`, local and never
//! committed, one `pre <tool>` or `post <tool>` line per call, appended
//! with one `write`. Nothing but the tool's name is kept. Written only
//! where guard rules apply (a KB without them is not slowed down).
//! [`unseen`] is what `kb check` reports.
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

fn path(ws: &Workspace, session: &str) -> Option<PathBuf> {
    let id = crate::seat::session_id(Some(session))?;
    ws.repo.as_ref().map(|r| {
        r.git_dir
            .join("writfold")
            .join(DIR)
            .join(format!("{id}.seen"))
    })
}

/// Note one call of `phase` (`pre` or `post`) in the event's session;
/// best effort, never a reason to change a decision.
pub fn mark(ws: &Workspace, input: &Map<String, Value>, cwd: &Path, phase: &str) {
    let text = |k: &str| input.get(k).and_then(Value::as_str);
    let (Some(session), Some(tool)) = (text("session_id"), text("tool_name")) else {
        return;
    };
    let Some(file) = path(ws, session) else {
        return;
    };
    let (rules, problems) = super::rules::all(&ws.root, cwd);
    if rules.is_empty() && problems.is_empty() {
        return;
    }
    let tool: String = tool
        .chars()
        .filter(|c| !c.is_whitespace())
        .take(120)
        .collect();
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
    let _ = f.write_all(format!("{phase} {tool}\n").as_bytes());
}

/// The tools the session used that no guard hook saw before the call,
/// sorted; `None` when nothing was noted for the session.
pub fn unseen(ws: &Workspace, session: &str) -> Option<Vec<String>> {
    use std::io::Read as _;
    let mut text = String::new();
    std::fs::File::open(path(ws, session)?)
        .ok()?
        .take(CAP)
        .read_to_string(&mut text)
        .ok()?;
    let (mut pre, mut post) = (Vec::new(), Vec::new());
    for line in text.lines() {
        match line.split_once(' ') {
            Some(("pre", tool)) => pre.push(tool),
            Some(("post", tool)) => post.push(tool),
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
