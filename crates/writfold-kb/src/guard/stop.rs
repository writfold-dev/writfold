//! A stop rule that blocks (#184): with `action = "block"` and `limit = N`
//! (default 1, at most 8) a `stop` rule whose requirement is unmet ends
//! the turn with `decision: "block"` and its reason, at most `limit` times
//! a turn ([`writfold_core::site::block_again`]). The count lives in the
//! session's draft: Claude Code marks a Stop that follows a block with
//! `stop_hook_active`, so a Stop without it starts a turn at zero. When the
//! limit is spent the turn ends, and the next session's inbox says which
//! rule was still unmet. A stop rule without `action` nudges as before.
use super::refused;
use super::require;
use super::rules::{Event, Rule};
use super::stop_audit::{First, Judged, record};
use crate::draft;
use crate::workspace::Workspace;
use serde_json::{Map, Value};
use std::path::Path;
use writfold_core::guard::{Fact, Mode, all_met, stop_join, stop_spend};
use writfold_core::site::block_again;

/// The draft key counting this turn's blocks.
pub const BLOCKED: &str = "stop_blocked";
/// The draft key naming the blocking rules a turn ended with unmet.
pub const SPENT: &str = "stop_block_spent";

fn count(d: &Map<String, Value>, active: bool) -> usize {
    match active {
        false => 0,
        true => d
            .get(BLOCKED)
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0),
    }
}

/// What the blocking stop rules say: the reason to block the end of this
/// turn, if an enforcing rule blocks, and stderr's lines for the audit
/// rules (#508), which are judged as enforcing ones and decide nothing.
#[derive(Default)]
pub struct Blocked {
    pub reason: Option<String>,
    pub stderr: String,
}

/// What an enforced stop rule still finds unmet right now: its refusal's
/// text, or `None`. Read only: no block is spent and nothing is drafted,
/// so a host may ask after every call what the stop would owe.
pub fn unmet(ws: &Workspace, cwd: &Path, now: i64, found: &[Rule]) -> Option<String> {
    let rules: Vec<&Rule> = found
        .iter()
        .filter(|r| r.event == Event::Stop && r.block.is_some() && r.mode == Mode::Enforce)
        .collect();
    if rules.is_empty() {
        return None;
    }
    let (evaluated, read) = require::evaluate_read(ws, cwd, now, &rules);
    rules.iter().zip(evaluated).find_map(|(rule, owed)| {
        let owed = owed?;
        let facts: Vec<Fact> = owed.iter().map(|o| o.fact).collect();
        (!all_met(&facts)).then(|| refused(rule, &owed, "", None, Some(&read)))
    })
}

/// The reason to block the end of this turn, or `None`.
pub fn blocks(
    ws: &Workspace,
    input: &Map<String, Value>,
    (cwd, local, session): (&Path, &Path, &str),
    now: i64,
    found: &[Rule],
) -> Result<Blocked, String> {
    let rules: Vec<&Rule> = found
        .iter()
        .filter(|r| r.event == Event::Stop && r.block.is_some())
        .collect();
    if rules.is_empty() {
        return Ok(Blocked::default());
    }
    let active = input
        .get("stop_hook_active")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut d = draft::load(local, session)
        .ok()
        .flatten()
        .unwrap_or_default();
    let blocked = count(&d, active);
    let (evaluated, read) = require::evaluate_read(ws, cwd, now, &rules);
    let (mut reasons, mut spent, mut audited) = (Vec::new(), Vec::new(), Vec::new());
    let mut first: Vec<First<'_>> = Vec::new();
    let (mut any, mut next) = (false, blocked);
    for (rule, owed) in rules.iter().zip(evaluated) {
        let Some(owed) = owed else { continue };
        let facts: Vec<Fact> = owed.iter().map(|o| o.fact).collect();
        let unmet = !all_met(&facts);
        let limit = rule.block.unwrap_or(1);
        let here = block_again(unmet, blocked, limit);
        any = stop_join(rule.mode, here, any);
        next = next.max(stop_spend(rule.mode, here, blocked));
        let tail = format!(
            "a guard, not enforcement; block {} of {limit} this turn",
            blocked + 1
        );
        let why = refused(rule, &owed, &tail, None, Some(&read));
        first.push((rule, if here { "block" } else { "pass" }));
        match (rule.mode, here) {
            (Mode::Enforce, true) => reasons.push(why),
            (Mode::Enforce, false) if unmet => spent.push(format!("{} ({})", rule.id, rule.path)),
            (Mode::Enforce, false) => {}
            (Mode::Audit, _) => audited.push(Judged {
                rule,
                decided: if here { "block" } else { "pass" },
                reason: why,
            }),
        }
    }
    d.insert(BLOCKED.into(), Value::from(if any { next } else { 0 }));
    if !spent.is_empty() {
        let line = format!("{} {}", crate::time::stamp(now), spent.join(", "));
        d.insert(SPENT.into(), Value::from(line));
    }
    draft::save(local, session, &d).map_err(|e| e.to_string())?;
    Ok(Blocked {
        reason: (!reasons.is_empty()).then(|| reasons.join("\n")),
        stderr: record(ws, session, now, (&audited, &first)),
    })
}

/// The inbox lines for sessions whose turn ended with a blocking rule
/// still unmet.
pub fn inbox(drafts: &[(String, Map<String, Value>)]) -> Vec<String> {
    drafts
        .iter()
        .filter_map(|(session, d)| {
            let spent = d.get(SPENT).and_then(Value::as_str)?;
            Some(format!(
                "stop-block {session} {spent}: the turn ended with the rule unmet\n"
            ))
        })
        .collect()
}
