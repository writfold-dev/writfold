//! The guards behind `writfold kb hook pre-tool-use` and `stop`. Each is a
//! guard, not enforcement: it sees only the calls the harness shows it and
//! reads a command line rather than running it.
//!
//! - The delivery guard ([`delivery`], `.writfold/deliveries/guard.toml`)
//!   runs first, unchanged; its denial wins.
//! - Guard rules ([`rules`], `.writfold/guards/<id>.toml`) refuse a named
//!   command or tool until the facts they require hold ([`require`]):
//!   `deny` or `ask`, decided by [`writfold_core::guard::decide`]. With no
//!   rule directory nothing is opened (the fast path); an unparsable rule
//!   file is skipped with a diagnostic; a matched rule whose requirement
//!   cannot be evaluated takes its action. A rule with `paths` matches
//!   only a call whose file they admit ([`paths`]), decided before the
//!   index is opened.
//! - A `stop` rule adds context ([`stop`]) once per session, or with
//!   `repeat = "turn"` once per user turn, and never while
//!   `stop_hook_active` is set; the session flag is its local draft.
pub mod after;
pub mod audit_end;
pub mod binding;
pub mod census;
pub mod check;
pub mod delivery;
mod delivery_body;
mod empty;
pub mod event;
pub mod flow;
pub mod flow_text;
pub mod flow_verb;
pub mod ledger;
pub mod ledger_scope;
pub mod ledger_turns;
pub mod log;
pub mod matched;
pub mod outbound;
pub mod paths;
pub mod positional;
pub mod posture;
pub(crate) mod pre;
pub mod record;
pub mod refusal;
mod report;
pub mod require;
pub mod rule_check;
pub mod rule_kinds;
mod rule_lists;
pub mod rule_words;
pub mod rules;
pub mod seen;
pub mod selftest;
pub mod site;
pub mod skill_decl;
pub mod status;
pub mod stop;
pub mod stop_audit;
mod stop_carried;
mod stop_keys;
pub mod stop_read;
pub mod stop_scope;
pub mod waived;
pub mod ways;
pub mod witness;

/// One read-only guard verb.
#[derive(Clone, Debug)]
pub enum GuardVerb {
    Status,
    /// `guard status --ways [--json]` (#249): the table of ways past a
    /// guard.
    Ways,
    /// `guard log [--rule ID] [--since AGE]` (AGE in seconds).
    Log {
        rule: Option<String>,
        since: Option<i64>,
    },
}

use crate::draft;
use crate::hook::HookOutput;
use crate::workspace::Workspace;
pub use report::execute as log_report;
use require::Owed;
use rules::{Event, Rule};
use serde_json::{Map, Value, json};
use std::path::Path;
use stop_carried::Turns;
use writfold_core::guard::{Decision, Fact, Mode, Repeat, nudge_with, stop_join};

/// The draft field that records this session's Stop nudge.
pub const NUDGED: &str = "nudged";

/// The key of a stop's input under which a host that keeps background tasks
/// lists the judged actor's running ones, each as `task.running:<id>` (#989).
pub const TASKS: &str = "writfold_tasks_running";

/// Why a rule did not pass: its ID, description and what is owed.
pub(crate) fn reason(rule: &Rule, owed: &[Owed], tail: &str) -> String {
    refused(rule, owed, tail, None, None)
}

/// A refusal that accounts for its call (#392): [`reason`] with the
/// command the rule matched, when it matched one, and the run that was
/// read with the pointer that chose it, and how to attach to another run.
pub(crate) fn refused(
    rule: &Rule,
    owed: &[Owed],
    tail: &str,
    command: Option<&str>,
    read: Option<&refusal::Read>,
) -> String {
    let mut what: Vec<&str> = Vec::new();
    for o in owed.iter().filter(|o| o.fact != Fact::Met) {
        if !what.contains(&o.text.as_str()) {
            what.push(&o.text);
        }
    }
    let description = match rule.description.is_empty() {
        true => String::new(),
        false => format!("{}; ", rule.description),
    };
    let mut said = String::new();
    if let Some(command) = command {
        said.push_str(&format!("refused for `{command}`; "));
    }
    if let Some(read) = read {
        said.push_str(&format!("{}; ", refusal::run_clause(read.found.as_ref())));
    }
    let next = match read.and_then(refusal::next) {
        Some(next) => format!("; {next}"),
        None => String::new(),
    };
    let ended = match &rule.lapsed {
        Some(day) => format!("audit ended on {day}; this rule now enforces\n"),
        None => String::new(),
    };
    format!(
        "{ended}writfold guard rule {} ({tail}): {description}{said}owes: {}{next} (rule: {})",
        rule.id,
        what.join("; "),
        rule.path
    )
}

fn quiet_with(stderr: String) -> HookOutput {
    HookOutput {
        stdout: String::new(),
        stderr,
    }
}

fn problems_note(problems: &[crate::defs::Problem]) -> String {
    problems.iter().map(crate::hook::broken::skipped).collect()
}

/// Decide one PreToolUse event ([`site::decide`]) under the
/// registration's posture and render it as Claude Code expects.
pub fn pre_tool_use(
    ws: &Workspace,
    input: &Map<String, Value>,
    places: (&Path, Option<&Path>),
    now: i64,
    posture: writfold_core::site::Posture,
) -> HookOutput {
    render(site::decide(ws, input, places, now, posture))
}

/// A site's decision as Claude Code's PreToolUse output: nothing on a
/// pass, its JSON on a denial or a question.
pub fn render(sited: site::Sited) -> HookOutput {
    if sited.delivery {
        return delivery::deny_output(&sited.reasons.join("\n"));
    }
    let verdict = match sited.decision {
        Decision::Pass => return quiet_with(sited.stderr),
        Decision::Deny => "deny",
        Decision::Ask => "ask",
    };
    let value = json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": verdict,
            "permissionDecisionReason": sited.reasons.join("\n"),
        }
    });
    HookOutput {
        stdout: format!("{value}\n"),
        stderr: sited.stderr,
    }
}

/// What the stop rules find unmet now, read only (see [`stop::unmet`]).
pub fn stop_owes(ws: &Workspace, cwd: &Path, now: i64) -> Option<String> {
    stop_owes_by(ws, cwd, now, None, Vec::new())
}

/// [`stop_owes`] for the stop of a child (`id`, `type`), as `agents` names
/// it (#725); `None`: the main agent. `running` names the actor's
/// background tasks that run, as [`TASKS`] does (#989).
pub fn stop_owes_by(
    ws: &Workspace,
    cwd: &Path,
    now: i64,
    child: Option<(&str, &str)>,
    running: Vec<String>,
) -> Option<String> {
    let mut who = match child {
        None => require::Who::seat(ws),
        Some((id, kind)) => {
            let mut input = Map::new();
            input.insert("agent_id".into(), Value::from(id));
            if !kind.is_empty() {
                input.insert("agent_type".into(), Value::from(kind));
            }
            if let Some(session) = &ws.seat.session {
                input.insert("session_id".into(), Value::from(session.as_str()));
            }
            require::Who::of(&input)
        }
    };
    who.running = running;
    let dirs = rules::dirs(&ws.root, cwd);
    if dirs.is_empty() {
        return None;
    }
    let (found, _) = rules::read(&dirs);
    let found: Vec<Rule> = found.iter().map(|r| r.at(now)).collect();
    stop::unmet(ws, cwd, now, &found, &who)
}

/// The Stop nudge: when a `stop` rule exists and its requirements are not
/// all met, add context once per session (or, with `repeat = "turn"`,
/// once per user turn). Called after the Stop draft is
/// saved; with no stop rule it opens nothing and spawns nothing.
pub fn stop(
    ws: &Workspace,
    input: &Map<String, Value>,
    cwd: &Path,
    now: i64,
) -> Result<HookOutput, String> {
    stop_judged(ws, input, (cwd, now), Turns::Kept).map(|(out, _)| out)
}

/// [`stop`], with the rules that block as fields, for a host that does not
/// read them out of the sentence and that carries an obligation from turn to
/// turn itself (`native::turn::carried`).
pub fn stop_told(
    ws: &Workspace,
    input: &Map<String, Value>,
    cwd: &Path,
    now: i64,
) -> Result<(HookOutput, Vec<stop::Stopped>), String> {
    stop_judged(ws, input, (cwd, now), Turns::Hosts)
}

fn stop_judged(
    ws: &Workspace,
    input: &Map<String, Value>,
    (cwd, now): (&Path, i64),
    turns: Turns,
) -> Result<(HookOutput, Vec<stop::Stopped>), String> {
    let dirs = rules::dirs(&ws.root, cwd);
    if dirs.is_empty() {
        return Ok((HookOutput::default(), Vec::new()));
    }
    let (found, problems) = rules::read(&dirs);
    let found: Vec<Rule> = found.iter().map(|r| r.at(now)).collect();
    let stderr = problems_note(&problems);
    let local = match &ws.repo {
        Some(repo) => repo.git_dir.join("writfold"),
        None => return Ok((quiet_with(stderr), Vec::new())),
    };
    let session = input
        .get("session_id")
        .and_then(Value::as_str)
        .unwrap_or("");
    let blocked = stop::blocks(ws, input, (cwd, &local, session), now, (&found, turns))?;
    let stderr = format!("{stderr}{}", blocked.stderr);
    let child = input.contains_key("agent_id");
    let owed = blocked.owed;
    if let Some(reason) = blocked.reason {
        let value = json!({"decision": "block", "reason": reason});
        let out = HookOutput {
            stdout: format!("{value}\n"),
            stderr,
        };
        return Ok((out, blocked.rows));
    }
    if child {
        // A child's stop is blocked or let go; the once-a-session nudge and
        // the broken-rules note are the main agent's (#720).
        let out = match owed {
            Some(owed) => told("SubagentStop", &owed, stderr),
            None => quiet_with(stderr),
        };
        return Ok((out, Vec::new()));
    }
    let (mut texts, audit_said) = nudges(ws, input, (cwd, &local, session), now, &found)?;
    texts.extend(owed);
    let stderr = format!("{stderr}{audit_said}");
    if let Some(block) = broken_once(&local, session, &problems, now)? {
        texts.insert(0, block);
    }
    if texts.is_empty() {
        return Ok((quiet_with(stderr), Vec::new()));
    }
    Ok((told("Stop", &texts.join("\n"), stderr), Vec::new()))
}

/// Words for the model at a stop that is let through.
fn told(event: &str, text: &str, stderr: String) -> HookOutput {
    let value = json!({
        "hookSpecificOutput": {"hookEventName": event, "additionalContext": text}
    });
    HookOutput {
        stdout: format!("{value}\n"),
        stderr,
    }
}

/// The draft key that records the session was told of broken rules.
const BROKEN_NOTED: &str = "broken_rules_noted";

/// The block of guard rule files that do not parse, once per session.
fn broken_once(
    local: &Path,
    session: &str,
    problems: &[crate::defs::Problem],
    now: i64,
) -> Result<Option<String>, String> {
    if problems.is_empty() {
        return Ok(None);
    }
    let Ok(Some(mut d)) = draft::load(local, session) else {
        return Ok(None);
    };
    if d.contains_key(BROKEN_NOTED) {
        return Ok(None);
    }
    let broken = crate::hook::broken::GUARD;
    let lines: Vec<String> = problems
        .iter()
        .map(|p| crate::hook::broken::entry(p, broken))
        .collect();
    d.insert(BROKEN_NOTED.into(), crate::time::stamp(now).into());
    draft::save(local, session, &d).map_err(|e| e.to_string())?;
    Ok(Some(
        crate::hook::broken::block(&lines).trim_end().to_owned(),
    ))
}

/// The stop rules' nudges that are due, with the closing line; empty
/// when none is.
fn nudges(
    ws: &Workspace,
    input: &Map<String, Value>,
    (cwd, local, session): (&Path, &Path, &str),
    now: i64,
    found: &[Rule],
) -> Result<(Vec<String>, String), String> {
    let stops: Vec<&Rule> = found
        .iter()
        .filter(|r| r.event == Event::Stop && r.block.is_none())
        .collect();
    if stops.is_empty() {
        return Ok((Vec::new(), String::new()));
    }
    let active = input
        .get("stop_hook_active")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let Ok(Some(mut d)) = draft::load(local, session) else {
        return Ok((Vec::new(), String::new()));
    };
    let nudged = d.contains_key(NUDGED);
    // Only the rules that may still nudge are evaluated: none while a stop
    // hook is already continuing the turn, and no once-a-session rule
    // after the session's nudge.
    let due: Vec<&Rule> = stops
        .into_iter()
        .filter(|r| nudge_with(r.repeat, active, nudged, &[Fact::Unmet]))
        .collect();
    if due.is_empty() {
        return Ok((Vec::new(), String::new()));
    }
    let (due, standing, left) = stop_read::kept(ws, &require::Who::of(input), due);
    stop_read::log_left(ws, session, now, &left);
    if due.is_empty() {
        return Ok((Vec::new(), String::new()));
    }
    let evaluated = require::evaluate(ws, cwd, now, &due);
    let (mut texts, mut audited) = (Vec::new(), Vec::new());
    let mut first: Vec<stop_audit::First<'_>> = Vec::new();
    let (mut fired, mut again) = (false, false);
    for ((rule, owed), st) in due.iter().zip(evaluated).zip(&standing) {
        let Some(owed) = owed else { continue };
        let facts: Vec<Fact> = owed.iter().map(|o| o.fact).collect();
        let here = nudge_with(rule.repeat, active, nudged, &facts);
        let tail = match rule.repeat {
            Repeat::Session => "a guard, not enforcement; once this session",
            Repeat::Turn => "a guard, not enforcement; once a turn",
        };
        first.push((rule, if here { "nudge" } else { "pass" }));
        fired = stop_join(rule.mode, here, fired);
        match (rule.mode, here) {
            (Mode::Enforce, true) => {
                again |= rule.repeat == Repeat::Turn;
                texts.push(stop_read::said(reason(rule, &owed, tail), st));
            }
            (Mode::Enforce, false) => {}
            (Mode::Audit, _) => audited.push(stop_audit::Judged {
                rule,
                decided: if here { "nudge" } else { "pass" },
                reason: reason(rule, &owed, tail),
            }),
        }
    }
    let said = stop_audit::record(ws, session, now, (&audited, &first));
    if !fired {
        return Ok((texts, said));
    }
    d.insert(NUDGED.into(), crate::time::stamp(now).into());
    draft::save(local, session, &d).map_err(|e| e.to_string())?;
    texts.push(
        match again {
            false => "Act on this or say why not; Writfold will not raise it again this session.",
            true => "Act on this or say why not; Writfold will not raise it again this turn.",
        }
        .into(),
    );
    Ok((texts, said))
}
