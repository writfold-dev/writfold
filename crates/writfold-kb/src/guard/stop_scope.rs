//! A scoped stop rule's answer for one call (#754, RFC
//! 2026-12-19-stop-scope), and the `admit` line that holds it. The scope is
//! read once, at the call, by the code that scopes a `pre-tool-use` rule
//! ([`super::matched::hits`]); the stop reads the answers and never the
//! command again ([`super::stop_read`]). The decision is the proved kernel
//! `writfold_core::guard::stopscope`; this module reads and writes.
use super::matched::{self, Call, Loaded};
use super::require::Who;
use super::rules::{Event, Rule};
use super::{event, ledger, ledger_scope, outbound, rule_kinds};
use crate::shell::Dir;
use crate::workspace::Workspace;
use serde_json::{Map, Value, json};
use std::path::Path;
use writfold_core::guard::Fact;
use writfold_core::rulescope::kind::Kind;

/// Where in a call's life the answer is taken.
#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Phase {
    /// Before the call runs: a shell call may yet write a file.
    Admit,
    /// After it ended: the tree's files are reported apart.
    Post,
}

/// The answers for one call: per rule its ID, scope digest and answer, and
/// the rule directories in view.
pub struct Answers {
    pub rules: Vec<(String, String, &'static str)>,
    pub guards: Vec<String>,
}

impl Answers {
    pub fn keys(&self) -> Map<String, Value> {
        ledger_scope::keys(&self.rules, &self.guards)
    }

    pub fn takes(&self) -> bool {
        self.rules.iter().any(|(_, _, s)| *s == "takes")
    }
}

/// `takes` over `doubt` over `apart`.
fn join(a: &'static str, b: &'static str) -> &'static str {
    match (a, b) {
        ("takes", _) | (_, "takes") => "takes",
        ("doubt", _) | (_, "doubt") => "doubt",
        _ => "apart",
    }
}

/// Whether a shell-written file could bring the rule in: it names writes
/// and no tool or command a shell call is not.
pub fn by_tree(rule: &Rule) -> bool {
    rule.kinds.contains(&Kind::Write) && rule.tools.is_empty() && rule.commands.is_empty()
}

fn classify(
    ws: &Workspace,
    rule: &Rule,
    call: &Call<'_>,
    (hits, phase): (&[matched::Hit<'_, '_>], Phase),
) -> &'static str {
    let mut out = "apart";
    let told = rule.kinds.is_empty() || rule_kinds::reported(call.input).is_some();
    for (dir, _, _, doubt) in hits.iter().filter(|h| h.1.id == rule.id) {
        let repo = match dir {
            Dir::At(d) => super::require::repos_fact(ws, &rule.repos, Path::new(d)),
            Dir::Unresolved(_) => Fact::Unknown,
        };
        let one = match (repo, doubt.is_some() || !told) {
            (Fact::Unmet, _) => "apart",
            (Fact::Met, false) => "takes",
            _ => "doubt",
        };
        out = join(out, one);
    }
    let unread = call.invocations.iter().any(outbound::opaque_read);
    let shell = event::is_shell(call.input);
    let open = (!rule.commands.is_empty() && unread)
        || (phase == Phase::Admit && shell && by_tree(rule));
    match (out, open) {
        ("apart", true) => "doubt",
        _ => out,
    }
}

/// Every scoped stop rule in view of the call, with its answer.
pub fn answers(ws: &Workspace, loaded: &Loaded, call: &Call<'_>, phase: Phase) -> Answers {
    let places = call.places();
    let hits = matched::hits(loaded, call, Event::Stop);
    let rules = loaded
        .scoped_stops(&places)
        .into_iter()
        .map(|r| {
            let said = classify(ws, r, call, (&hits, phase));
            (r.id.clone(), r.scope_digest(), said)
        })
        .collect();
    Answers {
        rules,
        guards: loaded.guard_dirs(&places),
    }
}

/// Every scoped stop rule in view of `places`, all in doubt.
pub fn doubts(loaded: &Loaded, places: &[std::path::PathBuf]) -> Answers {
    Answers {
        rules: loaded
            .scoped_stops(places)
            .into_iter()
            .map(|r| (r.id.clone(), r.scope_digest(), "doubt"))
            .collect(),
        guards: loaded.guard_dirs(places),
    }
}

/// The `admit` line for a call the site lets through.
pub fn admit_line(input: &Map<String, Value>, said: &Answers, now: i64) -> Value {
    let who = Who::of(input);
    let text = |k: &str| input.get(k).and_then(Value::as_str);
    let kind = super::rule_kinds::reported(input).map(|k| {
        super::rule_kinds::WORDS
            .iter()
            .find(|(_, w)| *w == k)
            .map_or("tool", |(w, _)| *w)
    });
    let mut line = json!({"schema": ledger::SCHEMA, "event": "admit",
        "at": crate::time::stamp(now), "session": who.session,
        "actor": who.actor, "actor_type": who.actor_type,
        "started_by": input.get("agent_id").map(|_| "main"),
        "call": text("tool_use_id"), "kind": kind.map(|k| if k == "write" { "file.write" } else { k }),
        "tool": text("tool_name"), "via": ledger::HOOK});
    if let (Some(map), repo) = (line.as_object_mut(), repo_of(input)) {
        map.insert("repo".into(), json!(repo));
        map.extend(said.keys());
    }
    line
}

/// The name of the repository a call's file is in, when it names a file.
fn repo_of(input: &Map<String, Value>) -> Option<String> {
    let cwd = Path::new(input.get("cwd").and_then(Value::as_str)?);
    let file = input
        .get("tool_input")
        .and_then(|t| t.get("file_path"))
        .and_then(Value::as_str)?;
    let abs = super::paths::absolute(cwd, Path::new(file));
    let top = abs.ancestors().skip(1).find(|d| d.join(".git").exists())?;
    top.file_name().map(|n| n.to_string_lossy().into_owned())
}

/// Append the call's `admit` line when a scoped stop rule is in view, or
/// the session already has a ledger (so a call is never a mark with no
/// line). `Err` when the line could not be written: the call is undecided.
pub fn admit(
    ws: &Workspace,
    input: &Map<String, Value>,
    (loaded, call): (&Loaded, &Call<'_>),
    now: i64,
) -> Result<(), String> {
    let Some(path) = input
        .get("session_id")
        .and_then(Value::as_str)
        .and_then(|s| ledger::path(ws, s))
    else {
        return Ok(());
    };
    let said = answers(ws, loaded, call, Phase::Admit);
    if said.rules.is_empty() && !path.exists() {
        return Ok(());
    }
    ledger::append(&path, &admit_line(input, &said, now))
}

/// Put the answers for the call on a `post-tool` line.
pub fn stamp(ws: &Workspace, line: &mut Value, event: &event::SiteEvent, (cwd, now): (&Path, i64)) {
    let Some(loaded) = Loaded::find(&ws.root, &[cwd.to_path_buf()], now) else {
        return;
    };
    let mut input = event.canonical();
    input.entry("cwd").or_insert_with(|| cwd.display().to_string().into());
    let call = Call::read(&input, cwd, None);
    let said = answers(ws, &loaded, &call, Phase::Post);
    if let Some(map) = line.as_object_mut() {
        map.insert("started_by".into(), json!((event.actor != "main").then_some("main")));
        map.insert("call".into(), json!(event.call));
        map.extend(said.keys());
    }
}
