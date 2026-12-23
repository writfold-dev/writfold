//! A stop rule that blocks (#184): with `action = "block"` and `limit = N`
//! (default 1, at most 8) a `stop` rule whose requirement is unmet ends
//! the turn with `decision: "block"` and its reason, at most `limit` times
//! a turn ([`writfold_core::site::block_again`]); what the agent's last turn
//! already ended owing does not block again ([`super::stop_carried`], #932). The count lives in the
//! session's draft: Claude Code marks a Stop that follows a block with
//! `stop_hook_active`, so a Stop without it starts a turn at zero. When the
//! limit is spent the turn ends, and the next session's inbox says which
//! rule was still unmet. A stop rule without `action` nudges as before.
use super::refused;
use super::require;
use super::rules::{Event, Rule};
use super::stop_audit::{First, Judged, record};
use super::stop_carried::{self, Turns};
use crate::draft;
use crate::workspace::Workspace;
use serde_json::{Map, Value};
use std::path::Path;
use writfold_core::guard::{Fact, Mode, all_met, stop_join};
use writfold_core::site::{block_again, still_owed};
use writfold_core::stopactor::{Count, count_of, spend_for, with_count};

/// The draft key counting this turn's blocks.
pub const BLOCKED: &str = "stop_blocked";
/// The draft key naming the blocking rules a turn ended with unmet.
pub const SPENT: &str = "stop_block_spent";

/// The draft key counting each child's blocks this turn: `{agent id: n}`.
pub const BLOCKED_BY: &str = "stop_blocked_by";

/// Main is actor 0; a child is its place in the sorted ids, plus one.
fn actor_no(ids: &[&String], id: Option<&String>) -> u64 {
    id.and_then(|id| ids.iter().position(|i| *i == id))
        .map_or(0, |at| at as u64 + 1)
}

/// The blocks each actor has spent, as [`Count`] entries: main's in
/// [`BLOCKED`], a child's under its id in [`BLOCKED_BY`] (one actor's blocks
/// are nothing of another's).
fn counts(d: &Map<String, Value>, ids: &[&String], active: bool) -> Vec<Count> {
    if !active {
        return Vec::new();
    }
    let num = |v: Option<&Value>| {
        v.and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0)
    };
    let mut out = vec![Count {
        actor: 0,
        blocked: num(d.get(BLOCKED)),
    }];
    let by = d.get(BLOCKED_BY).and_then(Value::as_object);
    for (at, id) in ids.iter().enumerate() {
        out.push(Count {
            actor: at as u64 + 1,
            blocked: num(by.and_then(|m| m.get(id.as_str()))),
        });
    }
    out
}

/// What the blocking stop rules say: the reason to block the end of this
/// turn, if an enforcing rule blocks, and stderr's lines for the audit
/// rules (#508), which are judged as enforcing ones and decide nothing.
#[derive(Default)]
pub struct Blocked {
    pub reason: Option<String>,
    pub stderr: String,
    /// The rules that block, as `reason` has them.
    pub rows: Vec<Stopped>,
    /// What an earlier turn ended owing and this one still owes, to tell the
    /// model once; nothing blocks on it.
    pub owed: Option<String>,
}

/// One stop rule that blocks the end of a turn, for a host that shows it
/// in parts.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Stopped {
    pub rule: String,
    pub file: String,
    /// What it owes; a rule that is never met says its own sentence.
    pub owes: String,
    /// The rule with everything that brought it in: the same again only
    /// when nothing since then did. `None` when that is not known.
    pub brought: Option<String>,
    /// No requirement of it can be met.
    pub never: bool,
}

impl Stopped {
    fn of(rule: &Rule, owed: &[require::Owed], st: &super::stop_read::Standing) -> Self {
        let never = rule.require.contains(&super::rules::Require::Never);
        let owes: Vec<&str> = (owed.iter())
            .filter(|one| !writfold_core::guard::met(one.fact))
            .map(|one| one.text.as_str())
            .collect();
        Stopped {
            rule: rule.id.clone(),
            file: rule.path.clone(),
            owes: match never && !rule.description.is_empty() {
                true => rule.description.clone(),
                false => owes.join("; "),
            },
            brought: brought(rule, st),
            never,
        }
    }
}

/// The rule with everything that brought it in, when that is known.
pub(super) fn brought(rule: &Rule, st: &super::stop_read::Standing) -> Option<String> {
    let by = match st {
        super::stop_read::Standing::Judged { by, .. } => by.as_ref(),
        super::stop_read::Standing::Left(_) => None,
    };
    by.map(|by| format!("{} {by}", rule.id))
}

/// What an enforced stop rule still finds unmet right now: its refusal's
/// text, or `None`. Read only: no block is spent and nothing is drafted,
/// so a host may ask after every call what the stop would owe.
pub fn unmet(
    ws: &Workspace,
    cwd: &Path,
    now: i64,
    found: &[Rule],
    who: &require::Who,
) -> Option<String> {
    let main = who.actor == "main";
    let rules: Vec<&Rule> = found
        .iter()
        .filter(|r| r.event == Event::Stop && r.block.is_some() && r.mode == Mode::Enforce)
        .filter(|r| super::require::scope_takes_stop(&r.agents, who.actor_type.as_deref(), main))
        .collect();
    let (rules, standing, _) = super::stop_read::kept(ws, who, rules);
    if rules.is_empty() {
        return None;
    }
    let (evaluated, read) = require::evaluate_read_for(ws, cwd, now, &rules, who);
    rules
        .iter()
        .zip(evaluated)
        .zip(&standing)
        .find_map(|((rule, owed), st)| {
            let owed = owed?;
            let facts: Vec<Fact> = owed.iter().map(|o| o.fact).collect();
            let why = refused(rule, &owed, "", None, Some(&read));
            (!all_met(&facts)).then(|| super::stop_read::said(why, st))
        })
}

/// Every actor's spent blocks, and which of them this stop's actor is.
fn tallied(d: &Map<String, Value>, child: Option<&String>, active: bool) -> (Vec<Count>, u64) {
    let mut ids: Vec<String> = d
        .get(BLOCKED_BY)
        .and_then(Value::as_object)
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    if let Some(id) = child
        && !ids.contains(id)
    {
        ids.push(id.clone());
    }
    ids.sort();
    let refs: Vec<&String> = ids.iter().collect();
    (counts(d, &refs, active), actor_no(&refs, child))
}

/// Set this actor's block count in the draft: the main agent's is
/// `BLOCKED`, a child's is its entry of `BLOCKED_BY`.
fn keep_counts(
    d: &mut Map<String, Value>,
    child: &Option<String>,
    (tally, actor, next): (&[Count], u64, usize),
) {
    let after = with_count(tally, actor, next);
    let kept = count_of(&after, actor);
    match child {
        None => {
            d.insert(BLOCKED.into(), Value::from(kept));
        }
        Some(id) => {
            let mut by = d
                .get(BLOCKED_BY)
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            by.insert(id.clone(), Value::from(kept));
            d.insert(BLOCKED_BY.into(), Value::Object(by));
        }
    }
}

/// The blocking stop rules that judge this actor's stop and that its scope
/// keys bring in (#754), with what brought each; a rule left out is logged
/// and judged no further.
fn in_scope<'r>(
    ws: &Workspace,
    found: &'r [Rule],
    (who, main): (&require::Who, bool),
    (session, now): (&str, i64),
) -> (Vec<&'r Rule>, Vec<super::stop_read::Standing>) {
    let rules: Vec<&Rule> = found
        .iter()
        .filter(|r| r.event == Event::Stop && r.block.is_some())
        .filter(|r| super::require::scope_takes_stop(&r.agents, who.actor_type.as_deref(), main))
        .collect();
    let (rules, standing, left) = super::stop_read::kept(ws, who, rules);
    super::stop_read::log_left(ws, session, now, &left);
    (rules, standing)
}

/// The reason to block the end of this turn, or `None`.
pub fn blocks(
    ws: &Workspace,
    input: &Map<String, Value>,
    (cwd, local, session): (&Path, &Path, &str),
    now: i64,
    (found, turns): (&[Rule], Turns),
) -> Result<Blocked, String> {
    let who = require::Who::of(input);
    let child = input
        .get("agent_id")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let (rules, standing) = in_scope(ws, found, (&who, child.is_none()), (session, now));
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
    let (tally, actor) = tallied(&d, child.as_ref(), active);
    let blocked = count_of(&tally, actor);
    let (evaluated, read) = require::evaluate_read_for(ws, cwd, now, &rules, &who);
    let (mut reasons, mut spent, mut audited) = (Vec::new(), Vec::new(), Vec::new());
    let mut first: Vec<First<'_>> = Vec::new();
    let mut rows = Vec::new();
    let (mut any, mut next) = (false, blocked);
    // What the turn owes now, whether or not it blocks: what a next turn may
    // carry.
    let owing = stop_carried::owing(&rules, &evaluated, &standing);
    let carried = turns == Turns::Kept && stop_carried::carried(&d, child.as_deref(), &owing);
    for ((rule, owed), st) in rules.iter().zip(evaluated).zip(&standing) {
        let Some(owed) = owed else { continue };
        let facts: Vec<Fact> = owed.iter().map(|o| o.fact).collect();
        let unmet = !all_met(&facts);
        let limit = rule.block.unwrap_or(1);
        let enforced = rule.mode == Mode::Enforce;
        let here = block_again(unmet, carried && enforced, blocked, limit);
        any = stop_join(rule.mode, here, any);
        next = next.max(count_of(&spend_for(&tally, actor, rule.mode, here), actor));
        let tail = format!(
            "a guard, not enforcement; block {} of {limit} this turn",
            blocked + 1
        );
        let why = super::stop_read::said(refused(rule, &owed, &tail, None, Some(&read)), st);
        first.push((rule, if here { "block" } else { "pass" }));
        match (rule.mode, here) {
            (Mode::Enforce, true) => {
                rows.push(Stopped::of(rule, &owed, st));
                reasons.push(why);
            }
            (Mode::Enforce, false) if still_owed(unmet, here) => {
                spent.push(format!("{} ({})", rule.id, rule.path))
            }
            (Mode::Enforce, false) => {}
            (Mode::Audit, _) => audited.push(Judged {
                rule,
                decided: if here { "block" } else { "pass" },
                reason: why,
            }),
        }
    }
    let counted = (tally.as_slice(), actor, if any { next } else { 0 });
    keep_counts(&mut d, &child, counted);
    if !spent.is_empty() {
        let line = format!("{} {}", crate::time::stamp(now), spent.join(", "));
        d.insert(SPENT.into(), Value::from(line));
    }
    // The turn ends here unless a rule blocks.
    let owed = match turns == Turns::Kept && reasons.is_empty() {
        true => stop_carried::ended(&mut d, child.as_deref(), &owing, carried),
        false => None,
    };
    draft::save(local, session, &d).map_err(|e| e.to_string())?;
    Ok(Blocked {
        reason: (!reasons.is_empty()).then(|| reasons.join("\n")),
        stderr: record(ws, session, now, (&audited, &first)),
        rows,
        owed,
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
