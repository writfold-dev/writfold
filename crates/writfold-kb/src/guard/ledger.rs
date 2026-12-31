//! The session ledger (#186, RFC 2026-11-27-session-ledger): what the
//! harness reported a session did, so a rule can require `saw:<kind>:…`.
//!
//! `<KB Git directory>/writfold/sessions/<session>.jsonl`, schema
//! `writfold-session-event/1`, local and never committed, mode 0600. One
//! line per event, each one `write` with `O_APPEND`, so two hooks never
//! interleave and the order of the file is the order of events (the `at`
//! stamp is never used for order). A `cut` line is written when the
//! context is cut (compaction or clear); an event before the last cut is
//! no longer in the model's context. No tool output, file contents or
//! prompt text is written: the kind, the tool, the subject (a command cut
//! to 200 characters, a path or a name), the actor and who reported it. A
//! subject that was cut says so (`"subject_cut": true`, #387): the last
//! command of such a line ran past the cut and is no witness. A read whose
//! harness reported its extent carries `"lines"` (#371): the first line
//! returned, the lines returned and the lines in the file.
//!
//! Nothing is written unless a rule that applies here uses `saw:`
//! ([`wanted`]). Reading is line by line: a line that does not parse (a
//! torn last line after a crash, say) makes the ledger `Partial`, as does
//! a file past 16 MiB, read to the cap. The decision is the proved
//! [`writfold_core::guard::require::saw_fact`]; `spec/SessionLedger.tla`
//! models the appends, the cut and the crash. This module is file IO and
//! matching, tested.
use super::binding::Binding;
use super::event::{Kind, SiteEvent};
use super::rules::{self, Require};
use crate::workspace::Workspace;
use serde_json::{Map, Value, json};
use std::io::{Read as _, Write as _};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use writfold_core::extent::Lines;

pub const SCHEMA: &str = "writfold-session-event/1";
/// The directory of ledgers, under `<KB Git directory>/writfold/`.
pub const DIR: &str = "sessions";
/// The most of a ledger that is read.
pub const CAP: u64 = 16 * 1024 * 1024;
/// The longest subject kept, in characters.
const SUBJECT: usize = 200;
/// Who writes a line from Claude Code's own hook.
pub(crate) const HOOK: &str = "hook:claude-code";

/// A session's ledger, when the KB is under Git and the session ID is
/// one (it names a file).
pub fn path(ws: &Workspace, session: &str) -> Option<PathBuf> {
    let id = crate::workspace::seat::session_id(Some(session))?;
    ws.repo.as_ref().map(|r| {
        r.git_dir
            .join("writfold")
            .join(DIR)
            .join(format!("{id}.jsonl"))
    })
}

/// Whether a rule that applies at `cwd` requires `saw:`, is a scoped stop
/// rule (#754), or a followed flow / `applies_to` guideline is declared
/// (#1883, #1884, #1885).
pub fn wanted(ws: &Workspace, cwd: &Path) -> bool {
    let (found, _) = rules::all(&ws.root, cwd);
    if found.iter().any(|r| {
        r.scoped()
            || (r.require.iter()).any(|q| matches!(q, Require::Saw(..) | Require::CheckpointFresh))
    }) {
        return true;
    }
    !super::flow_text::flows(ws, cwd).is_empty()
        || !super::guidelines::declared_guidelines(&ws.root, cwd).is_empty()
}

/// One event's line, as `via` reported it, with the working directory a
/// relative path is read against. A read's subject is its absolute path,
/// uncut, with the path relative to its repository and the SHA-256 of the
/// file's bytes as they are when the line is written (`null` when the
/// file cannot be read). A skill load's `digest` is that of the declared
/// instruction bytes as they are now (`skill`), `null` for a skill no file
/// declares (RFC 2026-12-19-skill-load-witness).
pub fn line(event: &SiteEvent, at: i64, via: &str, cwd: &Path) -> Value {
    line_with(event, (at, via, cwd), None)
}

/// [`line`] with the skill digest to write.
pub fn line_with(
    event: &SiteEvent,
    (at, via, cwd): (i64, &str, &Path),
    skill: Option<String>,
) -> Value {
    line_with_search(event, (at, via, cwd), skill, &[], false)
}

/// [`line_with`] carrying search hits and cut status for similar-places
/// verification (#1884).
pub fn line_with_search(
    event: &SiteEvent,
    (at, via, cwd): (i64, &str, &Path),
    skill: Option<String>,
    search_hits: &[String],
    search_cut: bool,
) -> Value {
    let is_read = event.kind == Kind::FileRead;
    let file_path = (is_read || (event.kind == Kind::Tool && event.looked))
        .then_some(event.subject.as_deref())
        .flatten()
        .map(|named| super::paths::absolute(cwd, Path::new(named)));
    let subject: Option<String> = match &file_path {
        Some(file) => Some(file.display().to_string()),
        None => event
            .subject
            .as_deref()
            .map(|s| s.chars().take(SUBJECT).collect()),
    };
    let cut = file_path.is_none()
        && event
            .subject
            .as_deref()
            .is_some_and(|s| s.chars().nth(SUBJECT).is_some());
    let path = file_path.as_deref().and_then(super::paths::in_repo);
    let digest = if is_read {
        file_path
            .as_deref()
            .and_then(|f| crate::gate::places::digest_file(f).ok())
            .or(skill)
    } else {
        skill
    };
    let mut out = json!({"schema": SCHEMA, "at": crate::time::stamp(at), "session": event.session,
        "actor": event.actor, "actor_type": event.actor_type, "event": "post-tool",
        "kind": event.kind.name(), "tool": event.tool, "subject": subject, "path": path,
        "digest": digest, "via": via});
    if let Some(map) = out.as_object_mut() {
        if cut {
            map.insert("subject_cut".into(), Value::Bool(true));
        }
        if let (true, Some(_), Some(l)) = (is_read, &file_path, event.lines) {
            let lines = json!({"first": l.first, "returned": l.returned, "total": l.total});
            map.insert("lines".into(), lines);
        }
        if !search_hits.is_empty() {
            map.insert("search_hits".into(), json!(search_hits));
        }
        if search_cut {
            map.insert("search_cut".into(), Value::Bool(true));
        }
        if let Some(call) = &event.call {
            map.insert("call".into(), Value::String(call.clone()));
        }
        if event.kind == Kind::Shell
            && let Some(code) = event.exit
        {
            map.insert("exit".into(), Value::from(code));
        }
    }
    out
}

/// A cut line: the context was cut (`compact`, `clear`, `rewind`).
pub fn cut(session: &str, at: i64, why: &str, via: &str) -> Value {
    json!({"schema": SCHEMA, "at": crate::time::stamp(at), "session": session,
        "event": "cut", "why": why, "via": via})
}

/// A withheld line (#1598): `call`'s text was withheld after a provider refusal,
/// so its `post-tool` read line never witnesses `saw:file.read:`.
pub fn withheld(session: &str, at: i64, actor: &str, call: &str, via: &str) -> Value {
    json!({"schema": SCHEMA, "at": crate::time::stamp(at), "session": session,
        "actor": actor, "event": "withheld", "call": call, "via": via})
}

/// Append one line with one `write`.
pub fn append(path: &Path, line: &Value) -> Result<(), String> {
    let fail =
        |e: std::io::Error| format!("cannot write the session ledger {}: {e}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)
        .map_err(fail)?;
    file.write_all(format!("{line}\n").as_bytes()).map_err(fail)
}

/// Record one event when a rule at `cwd` uses `saw:`: `Ok(false)` when
/// none does (nothing is written), `Err` when the line could not be.
pub fn record(
    ws: &Workspace,
    event: &SiteEvent,
    cwd: &Path,
    now: i64,
    via: &str,
) -> Result<bool, String> {
    if !wanted(ws, cwd) {
        return Ok(false);
    }
    let session = event.session.as_deref().unwrap_or("");
    let Some(path) = path(ws, session) else {
        return Err(format!(
            "cannot record the event: {} is not a session ID, or the KB is not under Git",
            if session.is_empty() {
                "the event names no session; it"
            } else {
                session
            }
        ));
    };
    let skill = match (event.kind, event.subject.as_deref()) {
        (Kind::Skill, Some(id)) => match super::skill_decl::declared(&ws.root, cwd, id) {
            super::skill_decl::Decl::Declared { digest, .. } => Some(digest),
            _ => None,
        },
        _ => None,
    };
    let mut line = line_with(event, (now, via, cwd), skill);
    super::stop_scope::stamp(ws, &mut line, event, (cwd, now));
    append(&path, &line).map(|()| true)
}

/// Cut a session's ledger, when it has one: an event before the cut is no
/// longer in the model's context.
pub fn cut_session(
    ws: &Workspace,
    session: &str,
    now: i64,
    why: &str,
    via: &str,
) -> Result<bool, String> {
    match path(ws, session) {
        Some(p) if p.is_file() => append(&p, &cut(session, now, why, via)).map(|()| true),
        _ => Ok(false),
    }
}

/// Record that `call`'s text was withheld after a provider refusal (#1598).
pub fn withheld_session(
    ws: &Workspace,
    session: &str,
    now: i64,
    actor: &str,
    call: &str,
    via: &str,
) -> Result<bool, String> {
    match path(ws, session) {
        Some(p) if p.is_file() => {
            append(&p, &withheld(session, now, actor, call, via)).map(|()| true)
        }
        _ => Ok(false),
    }
}

/// `kb hook post-tool-use`: record Claude Code's call; why it could not
/// be recorded, if it could not.
pub fn after_call(
    ws: &Workspace,
    input: &Map<String, Value>,
    cwd: &Path,
    now: i64,
) -> Option<String> {
    let mut event = Binding::claude_code().read_result(input, "hook");
    event.call = input
        .get("tool_use_id")
        .and_then(Value::as_str)
        .map(str::to_owned);
    if matches!(event.tool.as_str(), "Grep" | "search") {
        let (hits, cut) = super::similar::hook_search_meta(input);
        return super::similar::record_search(ws, &event, cwd, now, HOOK, &hits, cut).err();
    }
    record(ws, &event, cwd, now, HOOK).err()
}

/// `kb hook pre-compact`: cut the session's ledger; why it could not be
/// cut, if it could not.
pub fn cut_at_compact(ws: &Workspace, input: &Map<String, Value>, now: i64) -> Option<String> {
    let session = input.get("session_id").and_then(Value::as_str)?;
    cut_session(ws, session, now, "compact", HOOK).err()
}

/// `kb hook interrupt`: when Claude Code reports an interrupt with
/// `reason: "rewind"` (v2.1.335+, #1207), write a `rewind` cut line with
/// no prompt number so all credit since the cut ends; any other reason
/// writes nothing.
pub fn cut_at_interrupt(ws: &Workspace, input: &Map<String, Value>, now: i64) -> Option<String> {
    if input.get("reason").and_then(Value::as_str) != Some("rewind") {
        return None;
    }
    let session = input.get("session_id").and_then(Value::as_str)?;
    cut_session(ws, session, now, "rewind", HOOK).err()
}

/// Session start after a compaction or a clear: cut the ledger (best
/// effort; it must not block the start).
pub fn cut_at_start(ws: &Workspace, input: &Map<String, Value>, now: i64, source: Option<&str>) {
    if let (Some(why @ ("compact" | "clear")), Some(session)) =
        (source, input.get("session_id").and_then(Value::as_str))
    {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best effort; must not block start"
        )]
        let _ = cut_session(ws, session, now, why, HOOK);
    }
}

/// How much of a ledger could be read.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum State {
    Whole,
    /// Some line did not parse, or the file passed [`CAP`]; why.
    Partial(String),
    Unreadable(String),
}

/// One line that parsed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Line {
    pub cut: bool,
    /// Revocation line for a call whose text was withheld after refusal (#1598).
    pub withheld: bool,
    pub actor: String,
    /// The call ID when reported by the host (#754, #1598).
    pub call: Option<String>,
    pub kind: Option<Kind>,
    pub tool: String,
    pub subject: String,
    /// A read's path relative to its repository.
    pub path: Option<String>,
    /// A read's digest when it was recorded.
    pub digest: Option<String>,
    /// The subject was cut to its first 200 characters.
    pub subject_cut: bool,
    /// The write was found by comparing the tree after a shell call, not
    /// shown to a hook (`"found": "tree"`); it meets no `saw:` requirement.
    pub tree: bool,
    /// What a read returned of its file, when the harness reported it.
    pub lines: Option<Lines>,
    /// File paths returned by a search tool call (#1884).
    pub search_hits: Vec<String>,
    /// Whether the search call was cut/truncated (#1884).
    pub search_cut: bool,
    /// Recorded exit status for a shell command (`None` for legacy lines or
    /// hosts that do not report it, #1635).
    pub exit: Option<i32>,
}

impl Line {
    /// A cut line.
    pub fn cut() -> Self {
        Line {
            cut: true,
            withheld: false,
            actor: String::new(),
            call: None,
            kind: None,
            tool: String::new(),
            subject: String::new(),
            path: None,
            digest: None,
            subject_cut: false,
            tree: false,
            lines: None,
            search_hits: Vec::new(),
            search_cut: false,
            exit: None,
        }
    }
}

/// A ledger as read.
#[derive(Clone, Debug)]
pub struct Read {
    pub state: State,
    pub lines: Vec<Line>,
    /// The `admit` and `post-tool` lines as a scoped stop rule reads them
    /// (#754).
    pub scope: Vec<super::ledger_scope::ScopeLine>,
}

/// A read's `lines`, when all three are whole numbers.
fn lines(v: &Value) -> Option<Lines> {
    Some(Lines {
        first: v["first"].as_u64()?,
        returned: v["returned"].as_u64()?,
        total: v["total"].as_u64()?,
    })
}

fn parse(v: &Value) -> Option<Line> {
    if v["schema"] != SCHEMA {
        return None;
    }
    let s = |key: &str| v[key].as_str().unwrap_or("").to_owned();
    match v["event"].as_str()? {
        "cut" => Some(Line::cut()),
        "withheld" => Some(Line {
            cut: false,
            withheld: true,
            actor: s("actor"),
            call: v["call"].as_str().map(str::to_owned),
            kind: None,
            tool: String::new(),
            subject: String::new(),
            path: None,
            digest: None,
            subject_cut: false,
            tree: false,
            lines: None,
            search_hits: Vec::new(),
            search_cut: false,
            exit: None,
        }),
        "post-tool" => Some(Line {
            cut: false,
            withheld: false,
            actor: s("actor"),
            call: v["call"].as_str().map(str::to_owned),
            kind: Some(Kind::parse(v["kind"].as_str()?)?),
            tool: s("tool"),
            subject: s("subject"),
            path: v["path"].as_str().map(str::to_owned),
            digest: v["digest"].as_str().map(str::to_owned),
            subject_cut: v["subject_cut"].as_bool().unwrap_or(false),
            tree: v["found"] == "tree",
            lines: lines(&v["lines"]),
            search_hits: v["search_hits"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default(),
            search_cut: v["search_cut"].as_bool().unwrap_or(false),
            exit: v["exit"].as_i64().and_then(|n| i32::try_from(n).ok()),
        }),
        _ => None,
    }
}

/// Read a ledger. An absent file is a whole, empty ledger: nothing was
/// reported in this session.
pub fn read(path: &Path) -> Read {
    let empty = |state| Read {
        state,
        lines: Vec::new(),
        scope: Vec::new(),
    };
    let file = match crate::files::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return empty(State::Whole),
        Err(e) => return empty(State::Unreadable(e.to_string())),
    };
    let mut bytes = Vec::new();
    if let Err(e) = file.take(CAP + 1).read_to_end(&mut bytes) {
        return empty(State::Unreadable(e.to_string()));
    }
    let mut state = State::Whole;
    if bytes.len() as u64 > CAP {
        bytes.truncate(CAP as usize);
        state = State::Partial("it is larger than 16 MiB".into());
    }
    let text = String::from_utf8_lossy(&bytes);
    let (mut lines, mut scope) = (Vec::new(), Vec::new());
    let mut parts: Vec<&str> = text.split('\n').collect();
    // The text after the last newline is a line still being written, or
    // one a crash tore: never a line that parsed.
    let tail = parts.pop().unwrap_or("");
    if !tail.is_empty() && state == State::Whole {
        state = State::Partial("its last line is incomplete".into());
    }
    for part in parts.iter().filter(|p| !p.trim().is_empty()) {
        let value: Value = serde_json::from_str(part).unwrap_or(Value::Null);
        scope.extend(super::ledger_scope::line(&value));
        // An admit line is read by a scoped stop rule only.
        if super::ledger_scope::is_admit(&value) {
            continue;
        }
        match parse(&value) {
            Some(line) => lines.push(line),
            None if state == State::Whole => {
                state = State::Partial("a line does not parse".into());
            }
            None => {}
        }
    }
    Read {
        state,
        lines,
        scope,
    }
}

/// Resolve the 1-based `n`-th `post-tool` record of `actor` in the ledger
/// at `path` (#1838): `record=ledger:SESSION#N` shown to an agent counts
/// only that agent's own records, and the ledger resolves it by actor.
pub fn resolve_actor(path: &Path, actor: &str, n: usize) -> Option<Line> {
    if n == 0 {
        return None;
    }
    read(path)
        .lines
        .into_iter()
        .filter(|line| !line.cut && !line.withheld && line.actor == actor)
        .nth(n - 1)
}

#[cfg(test)]
mod tests;
