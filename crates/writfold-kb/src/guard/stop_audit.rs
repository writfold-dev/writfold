//! Audit mode on a stop rule (#508, RFC 2026-12-18-audit-stop-rules): the
//! rule is judged as an enforcing one, and only this module's record of
//! it, one guard-log line per evaluation (passes included) and a line on
//! stderr for what it would have done, leaves the stop. The stop's own
//! decision joins the rules through the proved
//! [`writfold_core::guard::stop_join`] and [`stop_spend`]
//! (`stop_audit_never_blocks`, `stop_audit_changes_no_other_rule`,
//! `stop_audit_spends_nothing`). The log line and the stderr text are
//! tested.
use super::log;
use super::rules::Rule;
use crate::workspace::Workspace;
use serde_json::{Value, json};

/// One audit rule's evaluation at a stop: what it decided had it
/// enforced (`block`, `nudge` or `pass`) and, if not a pass, why.
pub struct Judged<'r> {
    pub rule: &'r Rule,
    pub decided: &'static str,
    pub reason: String,
}

fn entry(ws: &Workspace, session: &str, now: i64, j: &Judged<'_>) -> Value {
    json!({"schema": log::SCHEMA, "at": crate::time::stamp(now), "via": "hook",
        "event": "stop", "session": session, "actor": "main", "rule": j.rule.id,
        "rule_path": j.rule.path, "rule_digest": log::digest(&log::file(ws, j.rule)),
        "mode": j.rule.mode.name(), "decided": j.decided, "effect": "pass",
        "owes": if j.decided == "pass" { Vec::new() } else { vec![j.reason.clone()] }})
}

/// A stop rule that was judged at this stop (enforcing or not), with what
/// it decided: `block`, `nudge` or `pass` (#719).
pub type First<'r> = (&'r Rule, &'static str);

/// The `matched` entries for the rules judged at this stop that have none
/// yet for the session and the rule file's bytes. Nothing without a
/// session.
fn firsts(
    ws: &Workspace,
    path: &std::path::Path,
    session: &str,
    now: i64,
    first: &[First<'_>],
) -> Vec<Value> {
    if session.is_empty() || first.is_empty() {
        return Vec::new();
    }
    let (seen, _) = log::read(path);
    let at = crate::time::stamp(now);
    (first.iter())
        .filter_map(|(rule, decided)| {
            let digest = log::digest(&log::file(ws, rule));
            let known = log::has_matched(&seen, session, &rule.id, &digest);
            (!known).then(|| log::matched(rule, &digest, (session, "hook", decided), &at))
        })
        .collect()
}

/// Write the log lines and say, on stderr, what each audit rule would
/// have done; with them go the first matches of the rules judged here
/// (#719), in the same write. A log that cannot be written is said too;
/// the stop is unchanged either way.
pub fn record(
    ws: &Workspace,
    session: &str,
    now: i64,
    (judged, first): (&[Judged<'_>], &[First<'_>]),
) -> String {
    if judged.is_empty() && first.is_empty() {
        return String::new();
    }
    let mut said = String::new();
    for j in judged.iter().filter(|j| j.decided != "pass") {
        said.push_str(&format!(
            "writfold kb hook: guard rule {} (audit) would {}: {}\n",
            j.rule.id, j.decided, j.reason
        ));
    }
    let mut entries: Vec<Value> = judged.iter().map(|j| entry(ws, session, now, j)).collect();
    if let Some(path) = log::path(ws) {
        entries.extend(firsts(ws, &path, session, now, first));
        if let Err(why) = log::append(&path, &entries) {
            said.push_str(&format!("writfold kb hook: {why}; the stop is unchanged\n"));
        }
    }
    said
}
