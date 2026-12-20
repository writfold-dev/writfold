//! What a shell call's reported writes are judged as, and what is written
//! about it (RFC 2026-12-19-shell-written-files): each write rule that
//! takes a file judges it as it would an edit of that path by that actor,
//! the ledger gets one line per file, the guard log one entry per rule,
//! and stderr one line per rule that would have refused. Nothing here
//! decides the call: the effect is the audit effect, proved to pass
//! (`guard::effect`, `effect_audit_passes`).
use crate::guard::require::{self, Owed, Place, Who};
use crate::guard::rules::Rule;
use crate::guard::{ledger, log};
use crate::workspace::Workspace;
use serde_json::{Value, json};
use std::path::Path;
use writfold_core::guard::{Decision, Fact, Mode, decide, effect};

/// The most ledger lines one call writes before one line counts the rest.
pub const MOST_LINES: usize = 64;
/// The most paths a stderr line names.
const NAMED: usize = 3;

/// One rule's judgement of the files it takes.
pub struct Judgement<'r> {
    pub rule: &'r Rule,
    /// The files, relative to their repositories.
    pub paths: Vec<String>,
    pub owes: Vec<String>,
    pub decided: Decision,
}

fn name(d: Decision) -> &'static str {
    match d {
        Decision::Pass => "pass",
        Decision::Deny => "deny",
        Decision::Ask => "ask",
    }
}

/// Judge each rule (`Rules` with the files it takes) at `cwd` for the
/// actor of `who`; a rule that does not apply to the actor is left out.
pub fn judge<'r>(
    ws: &Workspace,
    (cwd, now): (&Path, i64),
    who: &Who,
    takes: Vec<(&'r Rule, Vec<String>)>,
) -> Vec<Judgement<'r>> {
    let rules: Vec<&Rule> = takes.iter().map(|(r, _)| *r).collect();
    let pairs = [(Place::At(cwd.to_path_buf()), rules)];
    let Some((evaluated, _)) = require::evaluate_at(ws, now, &pairs, who)
        .into_iter()
        .next()
    else {
        return Vec::new();
    };
    (takes.into_iter().zip(evaluated))
        .filter_map(|((rule, paths), owed)| {
            let owed: Vec<Owed> = owed?;
            let facts: Vec<Fact> = owed.iter().map(|o| o.fact).collect();
            let owes = (owed.iter())
                .filter(|o| o.fact != Fact::Met)
                .map(|o| o.text.clone())
                .collect();
            Some(Judgement {
                rule,
                paths,
                owes,
                decided: decide(true, rule.action, &facts),
            })
        })
        .collect()
}

/// Who and what a report is about.
pub struct About<'a> {
    pub session: &'a str,
    pub call: &'a str,
    pub tool: &'a str,
    pub who: &'a Who,
    /// Who reports: the ledger line's `via` and the guard log entry's.
    pub via: (&'a str, &'a str),
}

/// The guard log's entries: one per judged rule (`paths` the files), or
/// one per rule with `"paths": null` when the call's writes are unknown.
pub fn entries(
    ws: &Workspace,
    about: &About<'_>,
    now: i64,
    judged: &[Judgement<'_>],
) -> Vec<Value> {
    judged
        .iter()
        .map(|j| entry(ws, about, now, j.rule, Some(j)))
        .collect()
}

pub fn unknown_entries(ws: &Workspace, about: &About<'_>, now: i64, rules: &[&Rule]) -> Vec<Value> {
    rules
        .iter()
        .map(|r| entry(ws, about, now, r, None))
        .collect()
}

fn entry(
    ws: &Workspace,
    about: &About<'_>,
    now: i64,
    rule: &Rule,
    j: Option<&Judgement<'_>>,
) -> Value {
    let decided = j.map(|j| j.decided);
    json!({"schema": log::SCHEMA, "event": "after", "at": crate::time::stamp(now),
        "via": about.via.1, "session": about.session, "actor": about.who.actor,
        "actor_type": about.who.actor_type, "rule": rule.id, "rule_path": rule.path,
        "rule_digest": log::digest(&log::file(ws, rule)), "mode": rule.mode.name(),
        "tool": about.tool, "call": about.call, "found": "tree",
        "paths": j.map(|j| j.paths.len()), "first": j.and_then(|j| j.paths.first()),
        "decided": decided.map_or("unknown", name),
        "effect": name(effect(Mode::Audit, decided.unwrap_or(Decision::Pass))),
        "owes": j.map_or_else(Vec::new, |j| j.owes.clone())})
}

/// The stderr lines: one per rule that would have refused.
pub fn notes(judged: &[Judgement<'_>]) -> String {
    let mut out = String::new();
    for j in judged.iter().filter(|j| j.decided != Decision::Pass) {
        let shown: Vec<&str> = j.paths.iter().take(NAMED).map(String::as_str).collect();
        let more = match j.paths.len() > NAMED {
            true => ", ...",
            false => "",
        };
        let verb = match j.decided {
            Decision::Ask => "asked",
            _ => "denied",
        };
        out.push_str(&format!(
            "writfold kb hook: guard rule {} did not judge {} file{} a shell call wrote ({}{more}); it would have {verb}: {}. Nothing was refused or reverted.\n",
            j.rule.id,
            j.paths.len(),
            if j.paths.len() == 1 { "" } else { "s" },
            shown.join(", "),
            j.owes.join("; ")
        ));
    }
    out
}

/// The stderr line for a call whose writes are unknown.
pub fn unknown_note(rules: &[&Rule], why: &str) -> String {
    let ids: Vec<&str> = rules.iter().map(|r| r.id.as_str()).collect();
    format!(
        "writfold kb hook: guard rule {} could not tell which files a shell call wrote ({why}); nothing was judged. Nothing was refused or reverted.\n",
        ids.join(", ")
    )
}

/// One written file, as the ledger holds it.
pub struct Written<'a> {
    pub abs: &'a Path,
    pub path: &'a str,
    pub repo: &'a str,
}

/// The ledger lines for `files`, at most [`MOST_LINES`], then one that
/// counts the rest. The lines say `"found": "tree"`: the write was found
/// by comparing the tree, not shown to a hook.
pub fn lines(about: &About<'_>, now: i64, files: &[Written<'_>]) -> Vec<Value> {
    let base = |subject: Option<String>, path: Option<&str>, repo: Option<&str>| {
        json!({"schema": ledger::SCHEMA, "at": crate::time::stamp(now),
            "session": about.session, "actor": about.who.actor,
            "started_by": (about.who.actor != "main").then_some("main"),
            "actor_type": about.who.actor_type, "event": "post-tool", "kind": "file.write",
            "found": "tree", "tool": about.tool, "call": about.call, "subject": subject,
            "path": path, "repo": repo, "digest": null, "via": about.via.0})
    };
    let mut out: Vec<Value> = (files.iter().take(MOST_LINES))
        .map(|w| {
            base(
                Some(w.abs.display().to_string()),
                Some(w.path),
                Some(w.repo),
            )
        })
        .collect();
    if files.len() > MOST_LINES {
        let mut count = base(None, None, None);
        count["more"] = json!(files.len() - MOST_LINES);
        out.push(count);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn past_the_cap_one_line_counts_the_rest() {
        let who = Who::of(&serde_json::Map::new());
        let about = About {
            session: "s",
            call: "c",
            tool: "Bash",
            who: &who,
            via: ("v", "w"),
        };
        let abs = std::path::PathBuf::from("/r/a");
        let one = Written {
            abs: &abs,
            path: "a",
            repo: "r",
        };
        let many: Vec<Written<'_>> = (0..70)
            .map(|_| Written {
                abs: one.abs,
                path: one.path,
                repo: one.repo,
            })
            .collect();
        let out = lines(&about, 0, &many);
        assert_eq!(out.len(), MOST_LINES + 1);
        assert_eq!(out[MOST_LINES]["more"], 6);
        assert_eq!(out[0]["found"], "tree");
        assert_eq!(lines(&about, 0, &many[..3]).len(), 3);
    }
}
