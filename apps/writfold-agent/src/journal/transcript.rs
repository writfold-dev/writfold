//! A child's transcript, read back from the journal (#527): what the
//! agent was asked, said, asked for, was refused and was given, one row to
//! a line in the order the journal wrote them, so `read agent:<id> La-Lb`
//! can show a parent the evidence behind a report without a second spawn.
//!
//! The rows are the journal's, not the model's account: a call the agent
//! asked for and the host refused is a `refused` row with the site's own
//! words, a call that ran has the row its intent made before it ran, and a
//! result is the text the tool returned (at most [`SHOWN`] lines of it;
//! the rest is counted). Tested-only: nothing here decides anything.
use super::decode::Line;
use std::collections::HashMap;
use writfold_core::guard::Decision;
use writfold_harness::{
    bus::Sender,
    engine::Engine,
    event::{Command, Event, View},
    id::{AgentId, CallId},
    tool::Status,
};

/// The most lines of one result a transcript shows.
pub const SHOWN: usize = 200;

fn status(status: Status) -> &'static str {
    match status {
        Status::Ok => "ok",
        Status::Error => "error",
        Status::Lost => "lost",
    }
}

/// Push `text` as rows, each line behind `lead`, the first as `head`.
fn rows(out: &mut Vec<String>, head: &str, text: &str) {
    let mut lines = text.lines();
    match lines.next() {
        Some(first) => out.push(format!("{head}{first}")),
        None => out.push(head.trim_end().to_owned()),
    }
    for line in lines {
        out.push(format!("  | {line}"));
    }
}

/// The transcript of `agent`: `None` when the journal holds nothing of it.
pub fn of(lines: &[Line], agent: AgentId) -> Option<String> {
    let owners: HashMap<CallId, AgentId> = (lines.iter())
        .filter_map(|line| match line {
            Line::Intent { call, agent, .. } => Some((*call, *agent)),
            Line::Applied(_)
            | Line::Released(_)
            | Line::Reconciled { .. }
            | Line::Abandoned { .. }
            | Line::Cleared { .. }
            | Line::Report(_)
            | Line::OutOfRequests(_)
            | Line::Goal(_)
            | Line::Stood(_)
            | Line::Given(_)
            | Line::ChangeOpen(_)
            | Line::ChangeClosed { .. }
            | Line::Fate(_)
            | Line::Asked { .. }
            | Line::PictureSent(_)
            | Line::PictureSettled(_)
            | Line::PictureLeft(_)
            | Line::TextWithheld(_)
            | Line::ComposeLook(_)
            | Line::External(_)
            | Line::Unknown { .. } => None,
        })
        .collect();
    let mut out: Vec<String> = Vec::new();
    let mut said = String::new();
    let mut parents = Parents::new(lines, agent);
    let mut local = LocalNumbers::default();
    for line in lines {
        if let Line::Applied(Event::ModelText { agent: who, text }) = line {
            if *who == agent {
                said.push_str(text);
            }
            continue;
        }
        let mut mine = parents.gave(line, &mut local);
        row(&mut mine, line, agent, &owners, &mut local);
        if !mine.is_empty() {
            if !said.is_empty() {
                rows(&mut out, "said: ", &said);
                said.clear();
            }
            out.extend(mine);
        }
    }
    if !said.is_empty() {
        rows(&mut out, "said: ", &said);
    }
    // What the parent was told of a report nothing judged (#1821).
    out.extend(parents.engine.report_note(agent));
    if out.is_empty() {
        return None;
    }
    let mut text = out.join("\n");
    text.push('\n');
    Some(text)
}

/// Per-agent 1-based call numbering (#1838): depends only on this agent's
/// own calls so sibling activity never changes its transcript bytes.
#[derive(Default)]
struct LocalNumbers {
    next: u64,
    by_call: HashMap<CallId, u64>,
}

impl LocalNumbers {
    fn of(&mut self, call: CallId) -> u64 {
        *self.by_call.entry(call).or_insert_with(|| {
            self.next = self.next.saturating_add(1);
            self.next
        })
    }
}

/// What a subagent's parent gave it: its task, the profile it named and its
/// later messages (#1110, #1191). None of it is an event of the journal: the
/// engine makes it from the parent's calls, so it is read from the commands
/// of a replay, which also reads it from an older journal.
struct Parents {
    agent: AgentId,
    engine: Engine,
    profiles: Vec<String>,
    parent: Option<AgentId>,
    /// The profile it was spawned with, until its task is said.
    profile: Option<String>,
    tasked: bool,
}

impl Parents {
    fn new(lines: &[Line], agent: AgentId) -> Self {
        let profiles = lines.iter().filter_map(|line| {
            let Line::Applied(Event::Profiles(list)) = line else {
                return None;
            };
            Some(list.iter().map(|profile| profile.id.clone()))
        });
        Self {
            agent,
            engine: Engine::new().0.with_digest(crate::digest::of),
            profiles: profiles.flatten().collect(),
            parent: None,
            profile: None,
            tasked: false,
        }
    }

    /// The rows the parent's side of `line` makes, the engine stepped by it.
    fn gave(&mut self, line: &Line, local: &mut LocalNumbers) -> Vec<String> {
        let mut out = Vec::new();
        if let Line::Applied(event) = line {
            for command in self.engine.step(event.clone()) {
                match command {
                    Command::Show(view) => self.shown(&mut out, view),
                    Command::Consult {
                        site: writfold_harness::site::Site::PostTool,
                        agent,
                        call: Some(call),
                        outcome: Some(outcome),
                        ..
                    } if agent == self.agent && call.kind == writfold_harness::tool::Kind::Ask => {
                        let num = local.of(call.id);
                        let head = format!("result: #{num} {}: ", status(outcome.status));
                        rows(&mut out, &head, &outcome.text);
                    }
                    _ => {}
                }
            }
        }
        out
    }

    fn shown(&mut self, out: &mut Vec<String>, view: View) {
        if let View::AgentAdded {
            agent,
            parent,
            name,
        } = view
        {
            if agent == self.agent {
                self.parent = parent;
                self.profile = self.profiles.contains(&name).then_some(name);
            }
        } else if let View::Prompt { agent, text, .. } = view {
            if agent == self.agent && self.parent.is_some() && !self.tasked {
                self.tasked = true;
                rows(out, "task from the parent: ", &text);
                if let Some(profile) = self.profile.take() {
                    out.push(format!("profile: {profile}"));
                }
            }
        } else if let View::MailDelivered { from, to, text } = view
            && to == self.agent
        {
            if from == Sender::Operator {
                rows(out, "message from the operator: ", &text);
            } else if self
                .parent
                .is_some_and(|parent| from == Sender::Agent(parent))
            {
                rows(out, "message from the parent: ", &text);
            }
        }
    }
}

/// The rows of one call the model asked for.
fn asked(out: &mut Vec<String>, tool: &str, subject: &str, args: &str) {
    let call = format!("{tool} {subject} {args}");
    rows(out, "asked: ", call.trim_end());
}

/// The rows one journal line makes for `agent`, if it is one of its own.
fn row(
    out: &mut Vec<String>,
    line: &Line,
    agent: AgentId,
    owners: &HashMap<CallId, AgentId>,
    local: &mut LocalNumbers,
) {
    match line {
        Line::Applied(Event::Prompt {
            agent: who, text, ..
        }) if *who == agent => {
            rows(out, "prompt: ", text);
        }
        Line::Applied(Event::ModelCall {
            agent: who,
            tool,
            subject,
            args,
            ..
        }) if *who == agent => asked(out, tool, subject, args),
        Line::Applied(Event::ModelCalls { agent: who, calls }) if *who == agent => {
            for call in calls {
                asked(out, &call.tool, &call.subject, &call.args);
                // An unread call never reached a site, so no Verdict row follows.
                if call.unread
                    && let Some(Err(reason)) = &call.wants
                {
                    rows(out, "refused: ", reason);
                }
            }
        }
        Line::Applied(Event::Verdict {
            agent: who,
            site,
            call: Some(call),
            verdict,
            ..
        }) if *who == agent && verdict.decision == Decision::Deny => {
            let num = local.of(*call);
            let head = format!("refused: #{num} at {}: ", site.name());
            rows(out, &head, &verdict.reason);
        }
        Line::Intent {
            call,
            agent: who,
            tool,
            subject,
            ..
        } if *who == agent => {
            let num = local.of(*call);
            out.push(format!("ran: #{num} {tool} {subject}"));
        }
        Line::Applied(Event::ToolReturned { call, outcome })
            if owners.get(call) == Some(&agent) =>
        {
            show_returned(out, local.of(*call), outcome);
        }
        Line::Applied(Event::Interrupt { agent: who }) if *who == agent => {
            out.push("interrupted by the operator".to_owned());
        }
        Line::Applied(_)
        | Line::Released(_)
        | Line::Intent { .. }
        | Line::Reconciled { .. }
        | Line::Abandoned { .. }
        | Line::Cleared { .. }
        | Line::Report(_)
        | Line::OutOfRequests(_)
        | Line::Goal(_)
        | Line::Stood(_)
        | Line::Given(_)
        | Line::ChangeOpen(_)
        | Line::ChangeClosed { .. }
        | Line::Fate(_)
        | Line::Asked { .. }
        | Line::PictureSent(_)
        | Line::PictureSettled(_)
        | Line::PictureLeft(_)
        | Line::TextWithheld(_)
        | Line::ComposeLook(_)
        | Line::External(_)
        | Line::Unknown { .. } => {}
    }
}

fn show_returned(out: &mut Vec<String>, num: u64, outcome: &writfold_harness::tool::Outcome) {
    let total = outcome.text.lines().count();
    let head = format!("result: #{num} {}: ", status(outcome.status));
    let shown: Vec<&str> = outcome.text.lines().take(SHOWN).collect();
    rows(out, &head, &shown.join("\n"));
    if total > SHOWN {
        out.push(format!("  | [{} lines not shown]", total - SHOWN));
    }
}

#[cfg(test)]
mod tests;
