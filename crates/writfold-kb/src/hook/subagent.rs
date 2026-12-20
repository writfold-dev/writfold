//! A child's start under Claude Code (#720, RFC
//! 2026-12-19-child-start-and-stop): `kb hook subagent-start` prints, as
//! context for the child, one line per enforcing pre-tool-use rule that can
//! refuse a call of its type, each with a `next:`; nothing when no rule can.
//! The host does not let a start be refused. The text is not what holds the
//! child: the rules are, at each call. The text saves the refused call.
use super::HookOutput;
use crate::guard::rules::{self, Event, Rule};
use crate::workspace::Workspace;
use serde_json::{Map, Value, json};
use std::path::Path;
use writfold_core::guard::Mode;

/// The line for one rule.
fn line(rule: &Rule) -> String {
    let owes = if rule.require.is_empty() {
        "nothing".to_owned()
    } else {
        rule.require
            .iter()
            .map(|q| q.name())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let scope: Vec<String> = rule
        .tools
        .iter()
        .cloned()
        .chain(rule.kinds.iter().map(|k| format!("{k:?}").to_lowercase()))
        .chain(rule.commands.iter().map(|c| c.join(" ")))
        .collect();
    let next = match rule.description.trim() {
        "" => format!("meet {owes} before the call"),
        text => text.to_owned(),
    };
    format!(
        "- {} ({}) judges {}; it owes {owes}; next: {next}",
        rule.id,
        format!("{:?}", rule.action).to_lowercase(),
        if scope.is_empty() {
            "your calls".to_owned()
        } else {
            scope.join(", ")
        }
    )
}

/// The start's answer.
pub fn start(
    ws: &Workspace,
    input: &Map<String, Value>,
    cwd: &Path,
    now: i64,
) -> Result<HookOutput, String> {
    let dirs = rules::dirs(&ws.root, cwd);
    if dirs.is_empty() {
        return Ok(HookOutput::default());
    }
    let flow = crate::guard::flow_text::show(ws, cwd, None);
    let (found, _) = rules::read(&dirs);
    let kind = input.get("agent_type").and_then(Value::as_str);
    let lines: Vec<String> = found
        .iter()
        .map(|r| r.at(now))
        .filter(|r| r.event == Event::PreToolUse && r.mode == Mode::Enforce)
        .filter(|r| crate::guard::require::takes_actor(&r.agents, kind))
        .map(|r| line(&r))
        .collect();
    if lines.is_empty() && flow.is_empty() {
        return Ok(HookOutput::default());
    }
    let mut text = String::new();
    if !flow.is_empty() {
        text.push_str(&format!("Flows in force:\n{}", cap_flow(&flow)));
    }
    if !lines.is_empty() {
        text.push_str(&format!(
            "Writfold: these guard rules judge your calls; a call that does not meet one is refused.\n{}",
            lines.join("\n")
        ));
    }
    let value = json!({"hookSpecificOutput": {
        "hookEventName": "SubagentStart", "additionalContext": text}});
    Ok(HookOutput {
        stdout: format!("{value}\n"),
        stderr: String::new(),
    })
}

/// The most of the flow text a child's start carries, in characters.
const FLOW_ROOM: usize = 3000;

/// The flow text cut at a line when it is over [`FLOW_ROOM`], with a last
/// line that says so and names the verb (a cut is said, never silent).
fn cap_flow(flow: &str) -> String {
    if flow.chars().count() <= FLOW_ROOM {
        return flow.to_owned();
    }
    let kept: String = flow.chars().take(FLOW_ROOM).collect();
    let at = kept.rfind('\n').map_or(0, |i| i + 1);
    format!(
        "{}[flow text cut; run writfold kb flow show for the rest]\n",
        &kept[..at]
    )
}
