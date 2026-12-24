//! Deciding the matched pre-tool-use rules of one call: each rule's
//! decision from its facts, its effect by its mode (an audit rule never
//! decides the call), the stderr lines for audit rules and for passes
//! that rested on a waiver, and the guard log's entries.
use super::matched::Group;
use super::refusal::{self, Member};
use super::require::{self, Context, Owed, Place};
use super::rules::Rule;
use super::{log, refused};
use crate::workspace::Workspace;
use serde_json::{Map, Value, json};
use writfold_core::guard::{Decision, Fact, Mode, all_met, call, decide, effect};

/// What the rules decided for the call.
pub struct Decided {
    pub decision: Decision,
    pub reasons: Vec<String>,
    pub stderr: String,
    /// One row per judged rule, for `guard check --json`.
    pub rules: Vec<Value>,
    /// The call's members, each with its own decision and whether it is a
    /// witness of the call's (#392), for `guard check --json`.
    pub members: Vec<Value>,
    /// How many members were refused only because they share the call.
    pub carried: usize,
}

fn name(d: Decision) -> &'static str {
    match d {
        Decision::Pass => "pass",
        Decision::Deny => "deny",
        Decision::Ask => "ask",
    }
}

/// One member of a call: its words joined, and why nobody judged it
/// (`None` when it was judged; A8 of #392).
pub type Command = (String, Option<&'static str>);

/// One log entry for a rule judged at a place.
pub struct Logged<'a> {
    pub via: &'static str,
    pub session: &'a str,
    /// The actor (`main`, or the harness's agent id) and its type.
    pub actor: &'a str,
    pub actor_type: Option<&'a str>,
    pub tool: &'a str,
    pub command: &'a str,
    pub dir: Option<String>,
    pub context: &'a Context,
}

/// The guard log entry for one judged rule.
pub fn entry(ws: &Workspace, rule: &Rule, owed: &[Owed], at: &Logged<'_>, now: i64) -> Value {
    let decided = decide(
        true,
        rule.action,
        &owed.iter().map(|o| o.fact).collect::<Vec<_>>(),
    );
    let owes: Vec<&str> = owed
        .iter()
        .filter(|o| o.fact != Fact::Met)
        .map(|o| o.text.as_str())
        .collect();
    let waived: Vec<String> = owed
        .iter()
        .flat_map(|o| &o.waived)
        .map(|w| format!("gate {}: {} @{}", w.gate, w.text, w.path))
        .collect();
    json!({"schema": log::SCHEMA, "at": crate::time::stamp(now), "via": at.via,
        "session": at.session, "actor": at.actor, "actor_type": at.actor_type, "rule": rule.id, "rule_path": rule.path,
        "rule_digest": log::digest(&log::file(ws, rule)), "mode": rule.mode.name(),
        "decided": name(decided), "effect": name(effect(rule.mode, decided)),
        "tool": at.tool, "command": log::command(at.command), "dir": at.dir,
        "repo": at.context.repo, "run": at.context.run, "owes": owes, "waived": waived,
        "pointer": at.context.read.found.as_ref().map(|f| f.level)})
}

/// Whether a judged rule is logged: every audit evaluation, every
/// enforcing decision that is not a pass, every pass on a waiver.
pub fn logged(rule: &Rule, owed: &[Owed]) -> bool {
    let facts: Vec<Fact> = owed.iter().map(|o| o.fact).collect();
    let decided = decide(true, rule.action, &facts);
    let waived = owed.iter().any(|o| !o.waived.is_empty());
    call::logged(rule.mode, decided, waived)
}

/// The stderr lines for a judged rule that let the call through.
pub fn notes(rule: &Rule, owed: &[Owed], text: &str) -> String {
    let facts: Vec<Fact> = owed.iter().map(|o| o.fact).collect();
    let decided = decide(true, rule.action, &facts);
    let mut out = String::new();
    if rule.mode == Mode::Audit && decided != Decision::Pass {
        out.push_str(&format!(
            "writfold kb hook: guard rule {} (audit) would {}: {text}\n",
            rule.id,
            name(decided)
        ));
    }
    if decided == Decision::Pass {
        for w in owed.iter().flat_map(|o| &o.waived) {
            out.push_str(&format!(
                "writfold kb hook: guard rule {} passed on a waiver: gate {}\n",
                rule.id, w.gate
            ));
        }
    }
    out
}

/// A judged rule as `guard check --json` shows it.
fn row(rule: &Rule, owed: &[Owed], command: &str, context: &Context) -> Value {
    let facts: Vec<Fact> = owed.iter().map(|o| o.fact).collect();
    let decided = decide(true, rule.action, &facts);
    let owes: Vec<&str> = owed
        .iter()
        .filter(|o| o.fact != Fact::Met)
        .map(|o| o.text.as_str())
        .collect();
    json!({"id": rule.id, "path": rule.path, "mode": rule.mode.name(), "command": command,
        "decided": name(decided), "effect": name(effect(rule.mode, decided)),
        "waived": owed.iter().any(|o| !o.waived.is_empty()), "owes": owes,
        "way_past": super::ways::for_requirements(&rule.require),
        "run": context.run, "pointer": context.read.found.as_ref().map(|f| f.level)})
}

/// The call's members (`commands`, each a simple command's words; the
/// tool's name for a call that is not a shell line), each with the
/// decision its own judged rules give it, and the line for the members
/// refused only because they share the call ([`refusal::carried_line`]).
fn account(
    commands: &[Command],
    judged: &[(String, Decision)],
    decision: Decision,
) -> (Vec<Value>, usize, Option<String>) {
    let members: Vec<Member> = (commands.iter())
        .map(|(c, left)| {
            let own = (judged.iter())
                .filter(|(command, _)| command == c)
                .fold(Decision::Pass, |d, (_, j)| {
                    writfold_core::guard::combine(d, *j)
                });
            let words: Vec<String> = c.split(' ').map(str::to_owned).collect();
            Member {
                left: *left,
                ..Member::new(&words, own)
            }
        })
        .collect();
    let owns: Vec<Decision> = members.iter().map(|m| m.own).collect();
    let rows = (members.iter())
        .map(|m| {
            json!({"command": m.command, "decided": name(m.own),
            "witness": refusal::names(m, decision), "not_judged": m.left})
        })
        .collect();
    let carried = call::carried(&owns, decision);
    (rows, carried, refusal::carried_line(&members, decision))
}

/// One judged rule's refusal text, naming its command, the doubt a rule
/// with word keys was kept on (#397) and the run it read ([`refused`]),
/// and its stderr notes.
fn say(
    out: &mut Decided,
    (rule, owed, judged): (&Rule, &[Owed], &call::Ruled),
    (member, doubt): (&str, Option<&str>),
    context: &Context,
) {
    let tail = "a guard, not enforcement";
    let shown = refusal::shown(member);
    let mut text = refused(rule, owed, tail, Some(&shown), Some(&context.read));
    if let Some(doubt) = doubt {
        let said = format!("refused for `{shown}`; ");
        let kept = format!("{said}{doubt}, and a doubt keeps the rule; ");
        text = text.replacen(&said, &kept, 1);
    }
    out.stderr.push_str(&notes(rule, owed, &text));
    if call::ruled(judged) != Decision::Pass && !out.reasons.contains(&text) {
        out.reasons.push(text);
    }
}

/// The call's members and the line for those refused with it, once the
/// call's decision is known.
fn settle(out: &mut Decided, commands: &[Command], tool: &str, owns: &[(String, Decision)]) {
    let (members, carried, line) = match commands.is_empty() {
        true => account(&[(tool.to_owned(), None)], owns, out.decision),
        false => account(commands, owns, out.decision),
    };
    (out.members, out.carried) = (members, carried);
    out.reasons.extend(line);
}

/// Remember the first judgment of each rule in the call.
fn note_first<'a>(first: &mut Vec<(&'a Rule, Decision)>, rule: &'a Rule, decided: Decision) {
    if !first.iter().any(|(r, _)| r.id == rule.id) {
        first.push((rule, decided));
    }
}

/// The `matched` entries for the rules that met this call and have none
/// yet for the session (#719). Nothing without a session.
fn first_matches(
    ws: &Workspace,
    path: &std::path::Path,
    (session, via): (&str, &str),
    rules: &[(&Rule, Decision)],
    now: i64,
) -> Vec<Value> {
    if session.is_empty() || rules.is_empty() {
        return Vec::new();
    }
    let (seen, _) = log::read(path);
    let at = crate::time::stamp(now);
    rules
        .iter()
        .filter_map(|(rule, decided)| {
            let digest = log::digest(&log::file(ws, rule));
            let known = log::has_matched(&seen, session, &rule.id, &digest);
            (!known).then(|| log::matched(rule, &digest, (session, via, name(*decided)), &at))
        })
        .collect()
}

/// Append the entries and the first matches in one write; a log that
/// cannot be written changes no decision.
fn write_log(
    ws: &Workspace,
    (mut entries, first): LogKept<'_>,
    (session, via): (&str, &str),
    now: i64,
    out: &mut Decided,
) {
    let Some(path) = log::path(ws) else { return };
    entries.extend(first_matches(ws, &path, (session, via), &first, now));
    if let Err(why) = log::append(&path, &entries) {
        out.stderr.push_str(&format!(
            "writfold kb hook: {why}; the decision is unchanged\n"
        ));
    }
}

/// Decide every group, log what the log keeps, and say what passed only
/// because of the mode or a waiver. `commands` are the call's members.
pub fn judge(
    ws: &Workspace,
    input: &Map<String, Value>,
    (groups, commands): (&[Group<'_>], &[Command]),
    now: i64,
) -> Decided {
    let who = require::Who::of(input);
    let evaluated = require::evaluate_at(ws, now, &pairs(groups), &who);
    match super::unbuilt::passed(input, &evaluated) {
        Some(passed) => passed,
        None => {
            let (mut out, kept) = ruled(ws, input, (groups, commands), (evaluated, &who), now);
            let session = input
                .get("session_id")
                .and_then(Value::as_str)
                .unwrap_or("");
            write_log(ws, kept, (session, super::event::via(input)), now, &mut out);
            out
        }
    }
}

/// [`judge`] with no fact read, for `why` (#1272): what the rules decide
/// for a hook whose time is over before the KB is read. Every matched
/// rule takes its action, and nothing is written to the guard log.
pub fn unread(
    ws: &Workspace,
    input: &Map<String, Value>,
    (groups, commands): (&[Group<'_>], &[Command]),
    now: i64,
    why: &str,
) -> Decided {
    let who = require::Who::of(input);
    let evaluated = require::unknown(&pairs(groups), why, false);
    ruled(ws, input, (groups, commands), (evaluated, &who), now).0
}

/// Each group's place with its rules.
fn pairs<'a>(groups: &[Group<'a>]) -> Vec<(Place, Vec<&'a Rule>)> {
    groups
        .iter()
        .map(|g| (g.place.clone(), g.rules.clone()))
        .collect()
}

/// What the guard log keeps of one decision: its entries, and the rules
/// that met the call, each with its decision.
type LogKept<'a> = (Vec<Value>, Vec<(&'a Rule, Decision)>);

/// [`judge`], once every group's facts are read; with what the log keeps.
fn ruled<'a>(
    ws: &Workspace,
    input: &Map<String, Value>,
    (groups, commands): (&'a [Group<'_>], &[Command]),
    (evaluated, who): (Vec<(require::Evaluated, Context)>, &require::Who),
    now: i64,
) -> (Decided, LogKept<'a>) {
    let session = input
        .get("session_id")
        .and_then(Value::as_str)
        .unwrap_or("");
    let tool = input.get("tool_name").and_then(Value::as_str).unwrap_or("");
    let mut out = Decided {
        decision: Decision::Pass,
        reasons: Vec::new(),
        stderr: String::new(),
        rules: Vec::new(),
        members: Vec::new(),
        carried: 0,
    };
    let mut entries = Vec::new();
    let mut first: Vec<(&Rule, Decision)> = Vec::new();
    let (mut ruled, mut owns): (Vec<_>, Vec<(String, Decision)>) = (Vec::new(), Vec::new());
    for (group, (results, context)) in groups.iter().zip(evaluated) {
        let dir = match &group.place {
            Place::At(d) => Some(d.display().to_string()),
            Place::Unknown(_) => None,
        };
        let (commands, doubts) = (&group.commands, &group.doubts);
        for (((rule, owed), command), doubt) in
            group.rules.iter().zip(results).zip(commands).zip(doubts)
        {
            let Some(owed) = owed else { continue };
            let facts: Vec<Fact> = owed.iter().map(|o| o.fact).collect();
            let judged = call::Ruled {
                mode: rule.mode,
                action: rule.action,
                met: all_met(&facts),
            };
            let member = match command.is_empty() {
                true => tool,
                false => command.as_str(),
            };
            say(
                &mut out,
                (rule, &owed, &judged),
                (member, doubt.as_deref()),
                &context,
            );
            out.rules.push(row(rule, &owed, command, &context));
            note_first(&mut first, rule, decide(true, rule.action, &facts));
            owns.push((member.to_owned(), call::ruled(&judged)));
            ruled.push(judged);
            if logged(rule, &owed) {
                let at = Logged {
                    via: super::event::via(input),
                    session,
                    actor: &who.actor,
                    actor_type: who.actor_type.as_deref(),
                    tool,
                    command,
                    dir: dir.clone(),
                    context: &context,
                };
                entries.push(entry(ws, rule, &owed, &at, now));
            }
        }
    }
    out.decision = call::decide_all(&ruled);
    settle(&mut out, commands, tool, &owns);
    (out, (entries, first))
}
