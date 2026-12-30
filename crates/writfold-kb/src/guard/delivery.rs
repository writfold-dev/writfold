//! G2b: `writfold kb hook pre-tool-use`, an optional guard for Claude
//! Code's PreToolUse event. It is a guard, not enforcement: it sees only
//! the tool calls the harness shows it, it reads a command line rather
//! than running it, and anything outside the configured commands passes.
//!
//! With no `.writfold/deliveries/guard.toml` in the KB (the default), or
//! no KB, it allows everything and prints nothing (fail open). With one:
//!
//! - a route (`routes`) names a posting command or tool, its mode and
//!   where its body is. The body must be read, and a postable candidate
//!   of that mode (same payload bytes, ready, not withdrawn, not yet
//!   recorded as posted) must hold it; a body it cannot read is denied;
//! - a listed command (`commands`) or tool (`tools`) keeps the lenient
//!   rule: known bytes need a postable candidate of any mode; unknown
//!   bytes need every live candidate of the run ready, and at least one.
//!
//! A command preceded by `cd`, `pushd` or a Git directory setting, or
//! carrying `-C`, acts somewhere else: its body file is never read from
//! the hook's directory ([`crate::shell::invocations`]).
//!
//! "Allow" means printing nothing, so Claude Code's own permission flow
//! still decides; a denial is the documented JSON with
//! `permissionDecision: "deny"` and the reason, which names the repair.
use super::delivery_body::{self as body, Matched};
use super::refusal::{self, Read};
use crate::deliver::config;
use crate::deliver::guarded::{self, Call};
use crate::hook::HookOutput;
use crate::index::query;
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use serde_json::{Map, Value, json};
use std::path::Path;

/// The full reason of a delivery denial (#392): the run it read with the
/// pointer that chose it, once for every form, and the command it judged.
fn reason(read: &Read, name: &str, why: String) -> String {
    let run = match &read.found {
        Some(f) => format!("run {}, {}", f.id, refusal::pointer(f.level)),
        None => "no current run".to_owned(),
    };
    let next = match refusal::next(read) {
        Some(next) => format!("; {next}"),
        None => String::new(),
    };
    format!("writfold delivery guard (a guard, not enforcement; {run}): for `{name}`: {why}{next}")
}

/// A delivery denial as Claude Code's PreToolUse output.
pub fn deny_output(reason: &str) -> HookOutput {
    let value = json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "deny",
            "permissionDecisionReason": reason,
        }
    });
    HookOutput {
        stdout: format!("{value}\n"),
        stderr: String::new(),
    }
}

/// What the delivery guard decided for one event.
pub struct Verdict {
    pub decision: writfold_core::guard::Decision,
    pub reasons: Vec<String>,
    /// Unclassified commands to keep in the guard log (`unclassified = "log"`).
    pub logged: Vec<String>,
}

/// Decide one PreToolUse event; `None` when the guard has nothing to say.
/// Every covered member is judged ([`super::outbound`]); without an
/// `unclassified` policy an unlisted member passes as under `pass`, with
/// no log line (#393: before, only the first covered member was judged).
pub fn judge(
    ws: &Workspace,
    input: &Map<String, Value>,
    cwd: &Path,
    now: i64,
) -> Result<Option<Verdict>, String> {
    judge_by(ws, input, cwd, &|ws, m| decide(ws, m, (cwd, now)))
}

/// [`judge`] with nothing read from the KB (#1272): every covered member
/// is denied for `why`. What a hook answers when its time is over before
/// the KB is read.
pub fn unread(
    ws: &Workspace,
    input: &Map<String, Value>,
    cwd: &Path,
    why: &str,
) -> Result<Option<Verdict>, String> {
    judge_by(ws, input, cwd, &|_, m| {
        Some(reason(&Read::default(), &m.name, why.to_owned()))
    })
}

/// [`judge`], each covered member decided by `decided`.
fn judge_by(
    ws: &Workspace,
    input: &Map<String, Value>,
    cwd: &Path,
    decided: &dyn Fn(&Workspace, &Matched) -> Option<String>,
) -> Result<Option<Verdict>, String> {
    use writfold_core::delivery::outbound::Unclassified;
    let Some(guard) = config::guard(&ws.root).map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let policy = guard.unclassified.unwrap_or(Unclassified::Pass);
    let out = super::outbound::judge(ws, &guard, policy, (input, cwd), decided);
    let logged = match policy {
        Unclassified::Log => out.unclassified,
        _ => Vec::new(),
    };
    Ok(Some(Verdict {
        decision: out.decision,
        reasons: out.reasons,
        logged,
    }))
}

/// One covered member's denial, read in the run of the directory the
/// member acts in (`cd ../api && gh pr comment …` reads `../api`'s), else
/// the event's, through the gatherer the guard rules use
/// ([`crate::runs::found_at`]; #392, design 2).
fn decide(ws: &Workspace, m: &Matched, (cwd, now): (&Path, i64)) -> Option<String> {
    let unread = Read::default();
    let tool = match GitTool::locate() {
        Ok(tool) => tool,
        Err(e) => {
            return Some(reason(
                &unread,
                &m.name,
                format!("cannot read the KB ({e})"),
            ));
        }
    };
    let viewed = Session::through_view(ws, &tool, now, crate::index::wait::work_left().is_some());
    let session = match viewed.or_else(|_| Session::for_decision(ws, &tool, now)) {
        Ok(session) => session,
        Err(e) => {
            return Some(reason(&unread, &m.name, super::unbuilt::unread(&e)));
        }
    };
    let at = m.acts.as_deref().unwrap_or(cwd);
    let found = crate::runs::facts::current_run(&session, Some(at));
    let rec = (found.as_ref()).and_then(|f| query::record(&session.conn, &f.id).ok().flatten());
    let mut read = Read {
        found,
        others_open: false,
    };
    let Some(rec) = rec else {
        let seat = ws.seat.moved_to(ws, at);
        let why = crate::declared::applies::another_project_at(ws, &seat).unwrap_or_else(|| {
            "no current KB run: start one, then writfold kb deliver prepare --mode M --from FILE"
                .into()
        });
        return Some(reason(&read, &m.name, why));
    };
    let found = crate::runs::facts::delivery_candidates(&session, &rec);
    let call = Call {
        name: &m.name,
        mode: m.mode.as_deref(),
        file_flag: m.file_flag.as_deref(),
        unread: m.unread(),
        spent_matches: false,
    };
    let why = guarded::decide(&ws.root, &rec.id, &found, &call, &m.read)?;
    if read.found.as_ref().is_some_and(|f| f.level != "session") {
        read.others_open = crate::runs::facts::others_open(&session, &rec.id);
    }
    Some(reason(&read, &m.name, why))
}

/// D19: after a routed call returns, remind the agent to record the post
/// of the candidate it carried. Silent when no guard is configured, the
/// call matches no route or command, or no candidate holds its bytes.
pub fn post_tool_use(
    ws: &Workspace,
    input: &Map<String, Value>,
    cwd: &Path,
    now: i64,
) -> Result<HookOutput, String> {
    let Some(guard) = config::guard(&ws.root).map_err(|e| e.to_string())? else {
        return Ok(HookOutput::default());
    };
    let Some(m) = body::matched(&guard, input, cwd) else {
        return Ok(HookOutput::default());
    };
    let tool = GitTool::locate().map_err(|e| e.to_string())?;
    let session = Session::open(ws, Some(&tool), false, now).map_err(|e| e.to_string())?;
    let rec = crate::runs::found_at(&session, m.acts.as_deref().unwrap_or(cwd))
        .and_then(|f| query::record(&session.conn, &f.id).ok().flatten());
    let Some(rec) = rec else {
        return Ok(HookOutput::default());
    };
    let found = crate::deliver::found::all(&session, &rec);
    let call = Call {
        name: &m.name,
        mode: m.mode.as_deref(),
        file_flag: m.file_flag.as_deref(),
        unread: m.unread(),
        spent_matches: false,
    };
    let Some(f) = guarded::posting(&found, &call, &m.read) else {
        return Ok(HookOutput::default());
    };
    let context = format!(
        "writfold: if {} posted it, record the post: writfold kb deliver posted {} --ref URL --by WHO (a statement; Writfold sees no post)",
        m.name, f.c.id
    );
    let value = json!({
        "hookSpecificOutput": {"hookEventName": "PostToolUse", "additionalContext": context}
    });
    Ok(HookOutput {
        stdout: format!("{value}\n"),
        stderr: String::new(),
    })
}
