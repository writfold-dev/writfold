//! `guard log [--rule ID] [--since AGE]`: what this machine's guard log
//! says about each loaded rule, stop rules included (#719). Counts are over the entries for the
//! rule file's current bytes, so editing a rule restarts its count; older
//! entries are reported as `earlier`, never added in. An audit rule that
//! would have refused, or never matched, is not a clean answer (exit 2).
//! Writfold never promotes a rule.
use super::log;
use super::rules::{self, Rule};
use crate::emit::Answers as _;
use crate::emit::{Answer, Frame, More, Output, Row};
use crate::error::{KbError, Result};
use crate::place::Place;
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use serde_json::Value;

/// The newest refusals shown per rule without `--rule`.
const SHOWN: usize = 5;

fn text(entry: &Value, key: &str) -> String {
    entry[key].as_str().unwrap_or("").to_owned()
}

/// One refusal as a continuation line.
fn refusal(entry: &Value, label: &'static str) -> More {
    let owes: Vec<&str> = entry["owes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let repo = entry["repo"].as_str().unwrap_or("an unknown repository");
    More {
        label,
        text: format!(
            "{} {} in {repo}; owes: {} (session {})",
            text(entry, "at"),
            text(entry, "command"),
            owes.join("; "),
            text(entry, "session")
        ),
        ..More::default()
    }
}

/// What a refused entry is called: an audit rule's would-be decision.
fn refusal_label(audit: bool, decided: Option<&str>) -> &'static str {
    match (audit, decided) {
        (true, Some("block")) => "would-block",
        (true, Some("nudge")) => "would-nudge",
        (true, Some("ask")) => "would-ask",
        (true, _) => "would-deny",
        (false, Some("ask")) => "ask",
        (false, _) => "deny",
    }
}

/// How many sessions the log covers (any entry names one).
#[derive(Clone, Copy)]
struct Sessions {
    covered: usize,
}

/// The distinct non-empty sessions of some entries.
fn distinct<'a>(entries: impl Iterator<Item = &'a Value>) -> Vec<&'a str> {
    let mut out: Vec<&str> = entries
        .filter_map(|e| e["session"].as_str())
        .filter(|s| !s.is_empty())
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The row's flags, and the `next:` line of an audit rule that never
/// refused.
fn flag(row: &mut Row, rule: &Rule, (deny, ask): (usize, usize), unmatched: bool) {
    let audit = rule.mode.name() == "audit";
    if audit {
        row.flags.push(match &rule.audit_until {
            Some(end) => format!("audit until {}", end.text),
            None => "audit".into(),
        });
    }
    if let Some(day) = &rule.lapsed {
        row.flags.push(format!("lapsed {day}"));
    }
    for (flag, n) in [("would-deny", deny), ("would-ask", ask)] {
        if audit && n > 0 {
            row.flags.push(flag.into());
        }
    }
    if unmatched {
        row.flags.push("unmatched".into());
    } else if audit && deny + ask == 0 {
        row.more.push(More {
            label: "next",
            text: format!("remove mode = \"audit\" from {} to enforce it", rule.path),
            ..More::default()
        });
    }
}

/// The row's line for the sessions that left a rule out by its scope.
fn left_note(left: &[&Value]) -> Option<More> {
    (!left.is_empty()).then(|| More {
        label: "scope",
        text: format!(
            "left out by its scope in {} sessions: no call its keys take",
            distinct(left.iter().copied()).len()
        ),
        ..More::default()
    })
}

/// The row for one rule over its entries; whether it is not clean.
fn rule_row(
    rule: &Rule,
    current: &str,
    mine: &[&Value],
    all: bool,
    sessions: Sessions,
) -> (Row, bool) {
    let current_entries: Vec<&Value> = mine
        .iter()
        .copied()
        .filter(|e| e["rule_digest"] == current)
        .collect();
    // A report of shell-written files is not a decision of the rule's own
    // (RFC 2026-12-19-shell-written-files): it is counted apart.
    let (after, current_entries): (Vec<&Value>, Vec<&Value>) = current_entries
        .into_iter()
        .partition(|e| super::after::read::is_after(e));
    let unjudged = super::after::read::Counts::of(after.iter().copied());
    // A rule left out by its scope was not judged (#754): not a decision,
    // and not a match.
    let (left, current_entries): (Vec<&Value>, Vec<&Value>) = current_entries
        .into_iter()
        .partition(|e| e["kind"] == "not-in-scope");
    let matched = distinct(current_entries.iter().copied());
    let counted: Vec<&Value> = (current_entries.iter().copied())
        .filter(|e| e["kind"] != "matched")
        .collect();
    let earlier = mine.len() - current_entries.len() - after.len() - left.len();
    let decided = |d: &str| counted.iter().filter(|e| e["decided"] == d).count();
    // A stop rule decides `block` or `nudge` where a call's rule decides
    // `deny` or `ask` (#508).
    let (deny, ask, pass) = (
        decided("deny") + decided("block"),
        decided("ask") + decided("nudge"),
        decided("pass"),
    );
    let since = counted
        .first()
        .map_or_else(|| "never".to_owned(), |e| text(e, "at"));
    let audit = rule.mode.name() == "audit";
    let mut row = Row {
        kind: "guard-log",
        id: rule.id.clone(),
        status: Some(rule.mode.name().into()),
        path: Some(rule.path.clone()),
        line: Some(1),
        ..Row::default()
    };
    let waived = counted
        .iter()
        .filter(|e| e["decided"] == "pass" && e["waived"].as_array().is_some_and(|w| !w.is_empty()))
        .count();
    let seen = format!("sessions={}/{}", matched.len(), sessions.covered);
    row.text = match audit {
        true => format!(
            "matched={} would-deny={deny} would-ask={ask} pass={pass} {seen} since {since}",
            counted.len()
        ),
        false => format!("deny={deny} ask={ask} passed-on-waiver={waived} {seen} since {since}"),
    };
    let refused: Vec<&&Value> = counted
        .iter()
        .rev()
        .filter(|e| e["decided"] != "pass")
        .collect();
    for e in refused.iter().take(if all { usize::MAX } else { SHOWN }) {
        let label = refusal_label(audit, e["decided"].as_str());
        row.more.push(refusal(e, label));
    }
    if earlier > 0 {
        row.more.push(More {
            label: "earlier",
            text: format!(
                "{earlier} entries are for an earlier version of the rule file and are not counted"
            ),
            ..More::default()
        });
    }
    let unmatched = current_entries.is_empty() && after.is_empty();
    row.more.extend(left_note(&left));
    flag(&mut row, rule, (deny, ask), unmatched);
    if !unjudged.none() {
        row.flags.push("!unjudged-write".into());
        row.text.push_str(&format!(" {}", unjudged.text()));
    }
    let unclean = unmatched || (audit && deny + ask > 0) || unjudged.would > 0;
    (row, unclean)
}

/// The current session's census holes (#716): a log that shows no refusal
/// proves nothing when a hook did not run.
fn holes_note(answer: &mut Answer, ws: &Workspace, now: i64) {
    let Some(id) = ws.seat.session.as_deref() else {
        return;
    };
    let found = super::census::sessions(ws, now);
    if let Some((session, _)) = found
        .iter()
        .find(|(s, _)| s.id == id && !s.holes.is_empty())
    {
        answer
            .notes
            .push(format!("!hole {}", super::census::line(session)));
    }
}

/// Rows for rule IDs in the log whose file is gone.
fn removed(answer: &mut Answer, entries: &[&Value], found: &[Rule]) {
    let mut ids: Vec<String> = entries
        .iter()
        .map(|e| text(e, "rule"))
        .filter(|id| !found.iter().any(|r| &r.id == id))
        .collect();
    ids.sort();
    ids.dedup();
    for id in ids {
        let n = entries.iter().filter(|e| e["rule"] == id.as_str()).count();
        answer.rows.push(Row {
            kind: "guard-log",
            id,
            status: Some("removed".into()),
            text: format!("{n} entries; the rule file is gone"),
            ..Row::default()
        });
    }
}

/// One row per unclassified command the delivery guard passed under
/// `unclassified = "log"` (#187), with how often: what to add to `local`
/// or route before turning on `ask`.
fn unclassified_rows(answer: &mut Answer, entries: &[&Value]) {
    let mut seen: Vec<(String, usize)> = Vec::new();
    for e in entries {
        let command = text(e, "command");
        match seen.iter_mut().find(|(c, _)| *c == command) {
            Some((_, n)) => *n += 1,
            None => seen.push((command, 1)),
        }
    }
    seen.sort();
    for (command, n) in seen {
        answer.rows.push(Row {
            kind: "guard-log",
            id: "unclassified".into(),
            status: Some("unclassified".into()),
            text: format!("{command} seen={n}: route it, or add it to local in .writfold/deliveries/guard.toml"),
            ..Row::default()
        });
    }
}

/// The trailer counts.
fn counts(all: &[&Value], rules: usize, unparsed: usize) -> Vec<(&'static str, usize)> {
    // A first match is not a decision.
    let entries: Vec<&Value> = (all.iter().copied())
        .filter(|e| {
            e["kind"] != "matched"
                && e["kind"] != "not-in-scope"
                && !super::after::read::is_after(e)
        })
        .collect();
    let total = |d: &str, mode: &str| {
        entries
            .iter()
            .filter(|e| e["decided"] == d && e["mode"] == mode)
            .count()
    };
    let mut out = vec![
        ("rules", rules),
        ("entries", entries.len()),
        (
            "would-deny",
            total("deny", "audit") + total("block", "audit"),
        ),
        ("would-ask", total("ask", "audit") + total("nudge", "audit")),
        ("deny", total("deny", "enforce")),
        ("ask", total("ask", "enforce")),
        ("unparsed", unparsed),
    ];
    let unjudged = super::after::read::Counts::of(all.iter().copied());
    if !unjudged.none() {
        out.push(("unjudged-write", unjudged.unjudged));
        out.push(("unjudged-write-would-refuse", unjudged.would));
    }
    out
}

/// Answer `guard log`.
pub fn execute(
    ws: &Workspace,
    request: &Place,
    (only, since): (Option<&str>, Option<i64>),
    now: i64,
) -> Result<Output> {
    let path = log::path(ws)
        .ok_or_else(|| KbError::Refused("the guard log needs a KB under Git".into()))?;
    let tool = GitTool::locate()?;
    let session = Session::open(ws, Some(&tool), false, now)?;
    let (entries, unparsed) = log::read(&path);
    let recent = |e: &&Value| match (since, e["at"].as_str().and_then(crate::time::parse)) {
        (None, _) => true,
        (Some(age), Some(at)) => now - at <= age,
        (Some(_), None) => false,
    };
    let unclassified: Vec<&Value> = (entries.iter())
        .filter(recent)
        .filter(|e| e["kind"] == "unclassified" && only.is_none())
        .collect();
    let entries: Vec<&Value> = entries
        .iter()
        .filter(recent)
        .filter(|e| e["kind"] != "unclassified")
        .filter(|e| only.is_none_or(|id| e["rule"] == id))
        .collect();
    let (found, _) = rules::all(&ws.root, &request.cwd);
    let mut found: Vec<Rule> = found.iter().map(|r| r.at(now)).collect();
    // Every loaded rule has a row: a stop rule logs its first match in a
    // session as a pre-tool-use rule does (#719).
    found.retain(|r| only.is_none_or(|id| r.id == id));
    found.sort_by(|a, b| a.id.cmp(&b.id));
    let mut answer = Answer::default();
    let mut unclean = false;
    let covered = Sessions {
        covered: distinct(entries.iter().copied()).len(),
    };
    for rule in &found {
        let mine: Vec<&Value> = entries
            .iter()
            .copied()
            .filter(|e| e["rule"] == rule.id.as_str())
            .collect();
        let (row, bad) = rule_row(
            rule,
            &log::digest(&log::file(ws, rule)),
            &mine,
            only.is_some(),
            covered,
        );
        unclean |= bad;
        answer.rows.push(row);
    }
    removed(&mut answer, &entries, &found);
    unclassified_rows(&mut answer, &unclassified);
    answer.counts = counts(&entries, found.len(), unparsed);
    if !unclassified.is_empty() {
        answer.counts.push(("unclassified", unclassified.len()));
    }
    holes_note(&mut answer, ws, now);
    answer.notes.push(format!(
        "from the local log {}: this machine only, never committed; a guard, not enforcement",
        path.display()
    ));
    if found.is_empty() && answer.rows.is_empty() {
        answer.unknown = Some("no-guards");
    }
    let frame = Frame {
        verb: "guard log".into(),
        args: [only.map(str::to_owned), since.map(|s| s.to_string())]
            .into_iter()
            .flatten()
            .collect(),
        budget: request.budget,
        cursor: request.cursor.clone(),
        json: request.json,
    };
    let mut output = session.emit(&answer, &frame)?;
    output.exit = if unclean { 2 } else { 0 };
    Ok(output)
}
