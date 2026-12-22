//! A scoped stop rule at the stop (#754, RFC 2026-12-19-stop-scope): the
//! session's ledger read once, each line's answer for the rule, and the
//! proved kernel `writfold_core::guard::stopscope` deciding whether the
//! rule is judged. A rule is left out only on a told absence: a ledger read
//! whole (every call let through has a line) in which every line answered
//! "not this rule". Anything less keeps the rule.
use super::ledger::{self, State};
use super::ledger_scope::ScopeLine;
use super::require::Who;
use super::rules::Rule;
use crate::workspace::Workspace;
use sha2::{Digest, Sha256};
use writfold_core::guard::Fact;
use writfold_core::guard::require::Ledger;
use writfold_core::guard::stopscope::{Scoped, Whose, in_stop_scope, stop_scope};

/// Whether a rule is judged at this stop, and what to say of it.
pub enum Standing {
    Judged {
        /// What brought a scoped rule in.
        brought: Option<String>,
        /// Why a scoped rule was kept on a doubt.
        doubt: Option<String>,
        /// The calls that brought it in, all of them, as one digest;
        /// `None` when that is not known: a doubt, an unscoped rule or a
        /// line without its call.
        by: Option<String>,
    },
    /// Left out by its scope, with the reason.
    Left(String),
}

impl Standing {
    pub fn judged(&self) -> bool {
        matches!(self, Standing::Judged { .. })
    }
}

fn plain() -> Standing {
    Standing::Judged {
        brought: None,
        doubt: None,
        by: None,
    }
}

/// Whose a line is, for the actor whose stop it is: walk `started_by`.
fn whose(line: &ScopeLine, stopper: &str, all: &[&ScopeLine]) -> Whose {
    let mut at = line.actor.clone();
    for _ in 0..8 {
        if at == stopper {
            return Whose::Within;
        }
        if at == "main" {
            return Whose::Outside;
        }
        let parent = all
            .iter()
            .find(|l| l.actor == at && l.started_by.is_some())
            .and_then(|l| l.started_by.clone());
        match parent {
            Some(p) => at = p,
            None => return Whose::Untold,
        }
    }
    Whose::Untold
}

/// What a line says of a rule: its answer, or a doubt.
fn scoped(line: &ScopeLine, rule: &Rule) -> Scoped {
    let named = line.answers.iter().flatten().find(|a| a.rule == rule.id);
    match named {
        Some(a) if a.digest == rule.scope_digest() => match a.said.as_str() {
            "takes" => Scoped::Takes,
            "apart" => Scoped::Apart,
            _ => Scoped::Doubt,
        },
        Some(_) => Scoped::Doubt,
        None => match (rule.home(), &line.guards) {
            (Some(dir), Some(seen)) if line.answers.is_some() && !seen.contains(&dir) => {
                Scoped::Apart
            }
            _ => Scoped::Doubt,
        },
    }
}

/// The ledger as the kernel reads it, with why when it is not whole: the
/// marks must hold no call let through that has no line.
fn state(ws: &Workspace, who: &Who, read: Option<&ledger::Read>) -> (Ledger, String) {
    let Some(read) = read else {
        return (Ledger::None, "no session is known".into());
    };
    match &read.state {
        State::Whole => {}
        State::Partial(why) => return (Ledger::Partial, why.clone()),
        State::Unreadable(why) => return (Ledger::Unreadable, why.clone()),
    }
    let session = who.session.as_deref().unwrap_or("");
    let passed = super::seen::passed_calls(ws, session).unwrap_or_default();
    let named = |call: &String| read.scope.iter().any(|l| l.call.as_ref() == Some(call));
    match passed.iter().find(|c| !named(c)) {
        Some(call) => (
            Ledger::Partial,
            format!("call {call} was let through and has no line"),
        ),
        None => (Ledger::Whole, String::new()),
    }
}

/// The lines that count: an `admit` line a later `post-tool` line of the
/// same call supersedes is dropped.
fn live(read: &ledger::Read) -> Vec<&ScopeLine> {
    read.scope
        .iter()
        .enumerate()
        .filter(|(at, l)| {
            !(l.admit
                && l.call.is_some()
                && read.scope[at + 1..]
                    .iter()
                    .any(|n| !n.admit && n.call == l.call))
        })
        .map(|(_, l)| l)
        .collect()
}

fn one(
    rule: &Rule,
    (ledger, why): &(Ledger, String),
    lines: &[&ScopeLine],
    stopper: &str,
) -> Standing {
    let pairs: Vec<(Whose, Scoped)> = lines
        .iter()
        .map(|l| (whose(l, stopper, lines), scoped(l, rule)))
        .collect();
    let fact = stop_scope(
        match ledger {
            Ledger::Whole => Ledger::Whole,
            Ledger::Partial => Ledger::Partial,
            Ledger::Unreadable => Ledger::Unreadable,
            Ledger::None => Ledger::None,
            Ledger::Unreported => Ledger::Unreported,
        },
        &pairs,
    );
    if in_stop_scope(true, fact) {
        let brought = lines
            .iter()
            .zip(&pairs)
            .find(|(_, (w, s))| matches!(w, Whose::Within) && matches!(s, Scoped::Takes))
            .map(|(l, _)| l.what.clone());
        let doubts = pairs
            .iter()
            .filter(|(w, s)| matches!(s, Scoped::Doubt) && !matches!(w, Whose::Outside))
            .count();
        let doubt = match (fact, brought.is_some()) {
            (Fact::Unknown, _) if !matches!(ledger, Ledger::Whole) => {
                Some(format!("the session's ledger was not read whole ({why})"))
            }
            (Fact::Unknown, _) => Some(format!("{doubts} lines do not answer for this rule")),
            _ => None,
        };
        let calls: Option<Vec<&str>> = (lines.iter().zip(&pairs))
            .filter(|(_, (w, s))| matches!(w, Whose::Within) && matches!(s, Scoped::Takes))
            .map(|(l, _)| l.call.as_deref())
            .collect();
        let by = calls
            .filter(|calls| doubt.is_none() && !calls.is_empty())
            .map(|calls| crate::index::hex(&Sha256::digest(calls.join("\n"))));
        return Standing::Judged { brought, doubt, by };
    }
    Standing::Left(format!(
        "no call by {stopper}, or an actor it started, that these keys take (ledger whole, {} lines)",
        lines.len()
    ))
}

/// Whether each rule is judged at the stop of the actor `who`.
pub fn standing(ws: &Workspace, who: &Who, rules: &[&Rule]) -> Vec<Standing> {
    if !rules.iter().any(|r| r.scoped()) {
        return rules.iter().map(|_| plain()).collect();
    }
    let read = who
        .session
        .as_deref()
        .and_then(|s| ledger::path(ws, s))
        .map(|p| ledger::read(&p));
    let ledger = state(ws, who, read.as_ref());
    let lines = read.as_ref().map(live).unwrap_or_default();
    rules
        .iter()
        .map(|r| match r.scoped() {
            true => one(r, &ledger, &lines, &who.actor),
            false => plain(),
        })
        .collect()
}

/// The rules judged at this stop, with what brought each in.
pub fn kept<'r>(
    ws: &Workspace,
    who: &Who,
    rules: Vec<&'r Rule>,
) -> (Vec<&'r Rule>, Vec<Standing>, Vec<(&'r Rule, String)>) {
    let all = standing(ws, who, &rules);
    let mut judged = Vec::new();
    let mut stood = Vec::new();
    let mut left = Vec::new();
    for (rule, st) in rules.into_iter().zip(all) {
        match st {
            Standing::Left(why) => left.push((rule, why)),
            st => {
                judged.push(rule);
                stood.push(st);
            }
        }
    }
    (judged, stood, left)
}

/// A refusal's text with what brought the rule in, after its reason.
pub fn said(text: String, st: &Standing) -> String {
    match st {
        Standing::Judged {
            brought: Some(by), ..
        } => text.replacen("owes: ", &format!("brought in by: {by}; owes: "), 1),
        Standing::Judged { doubt: Some(d), .. } => {
            text.replacen("owes: ", &format!("kept on a doubt: {d}; owes: "), 1)
        }
        _ => text,
    }
}

/// The guard log's entry for a rule left out by its scope, once per session
/// and rule file (as the `matched` entry is), so `guard log` can say so.
pub fn log_left(ws: &Workspace, session: &str, now: i64, left: &[(&Rule, String)]) {
    use super::log;
    let Some(path) = log::path(ws).filter(|_| !session.is_empty() && !left.is_empty()) else {
        return;
    };
    let (seen, _) = log::read(&path);
    let at = crate::time::stamp(now);
    let entries: Vec<serde_json::Value> = left
        .iter()
        .filter_map(|(rule, why)| {
            let digest = log::digest(&log::file(ws, rule));
            let known = seen.iter().any(|e| {
                e["kind"] == "not-in-scope"
                    && e["session"] == session
                    && e["rule"] == rule.id.as_str()
                    && e["rule_digest"] == digest.as_str()
            });
            (!known).then(|| {
                serde_json::json!({"schema": log::SCHEMA, "at": at, "via": "hook",
                "session": session, "kind": "not-in-scope", "rule": rule.id,
                "rule_path": rule.path, "rule_digest": digest, "mode": rule.mode.name(),
                "decided": "not-in-scope", "why": why})
            })
        })
        .collect();
    // A log that cannot be written changes no decision.
    #[expect(
        clippy::let_underscore_must_use,
        reason = "best effort; the stop is unchanged"
    )]
    let _ = log::append(&path, &entries);
}
