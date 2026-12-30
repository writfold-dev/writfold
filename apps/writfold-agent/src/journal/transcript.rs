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
            | Line::Fate(_) => None,
        })
        .collect();
    let mut out: Vec<String> = Vec::new();
    let mut said = String::new();
    let mut parents = Parents::new(lines, agent);
    for line in lines {
        if let Line::Applied(Event::ModelText { agent: who, text }) = line {
            if *who == agent {
                said.push_str(text);
            }
            continue;
        }
        let mut mine = parents.gave(line);
        row(&mut mine, line, agent, &owners);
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
    fn gave(&mut self, line: &Line) -> Vec<String> {
        let mut out = Vec::new();
        if let Line::Applied(event) = line {
            for command in self.engine.step(event.clone()) {
                if let Command::Show(view) = command {
                    self.shown(&mut out, view);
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
            && self
                .parent
                .is_some_and(|parent| from == Sender::Agent(parent))
        {
            rows(out, "message from the parent: ", &text);
        }
    }
}

/// The rows of one call the model asked for.
fn asked(out: &mut Vec<String>, tool: &str, subject: &str, args: &str) {
    let call = format!("{tool} {subject} {args}");
    rows(out, "asked: ", call.trim_end());
}

/// The rows one journal line makes for `agent`, if it is one of its own.
fn row(out: &mut Vec<String>, line: &Line, agent: AgentId, owners: &HashMap<CallId, AgentId>) {
    match line {
        Line::Applied(Event::Prompt { agent: who, text }) if *who == agent => {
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
            let head = format!("refused: #{} at {}: ", call.0, site.name());
            rows(out, &head, &verdict.reason);
        }
        Line::Intent {
            call,
            agent: who,
            tool,
            subject,
            ..
        } if *who == agent => out.push(format!("ran: #{} {tool} {subject}", call.0)),
        Line::Applied(Event::ToolReturned { call, outcome })
            if owners.get(call) == Some(&agent) =>
        {
            let total = outcome.text.lines().count();
            let head = format!("result: #{} {}: ", call.0, status(outcome.status));
            let shown: Vec<&str> = outcome.text.lines().take(SHOWN).collect();
            rows(out, &head, &shown.join("\n"));
            if total > SHOWN {
                out.push(format!("  | [{} lines not shown]", total - SHOWN));
            }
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
        | Line::Fate(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use writfold_harness::{
        site::{Site, Verdict},
        tool::{Kind, Outcome, Receipt},
    };

    fn asked(agent: u32, subject: &str) -> Line {
        Line::Applied(Event::ModelCall {
            agent: AgentId(agent),
            tool: "read".into(),
            kind: Kind::Read,
            subject: subject.into(),
            args: "L1-L2".into(),
        })
    }

    fn intent(call: u64, agent: u32, subject: &str) -> Line {
        Line::Intent {
            call: CallId(call),
            agent: AgentId(agent),
            tool: "read".into(),
            subject: subject.into(),
            args: String::new(),
            held: Vec::new(),
        }
    }

    fn returned(call: u64, text: &str) -> Line {
        Line::Applied(Event::ToolReturned {
            call: CallId(call),
            outcome: Outcome {
                did: Vec::new(),
                status: Status::Ok,
                text: text.into(),
                receipt: Receipt {
                    record: None,
                    source: None,
                    coverage: writfold_harness::tool::Coverage::Whole,
                    lines: None,
                },
            },
        })
    }

    #[test]
    fn an_unread_child_call_has_one_refusal_without_a_site_verdict() {
        let mut call = writfold_harness::event::Wanted::spawn("child".into(), "{}".into());
        call.unread = true;
        call.wants = Some(Err("spawn: missing task".into()));
        let lines = [Line::Applied(Event::ModelCalls {
            agent: AgentId(1),
            calls: vec![call],
        })];
        let text = of(&lines, AgentId(1)).unwrap_or_default();
        assert_eq!(
            text,
            "asked: spawn child {}\nrefused: spawn: missing task\n"
        );
        assert!(of(&lines, AgentId(2)).is_none());
    }

    #[test]
    fn a_transcript_is_one_agents_rows_in_the_order_written() {
        let journal = [
            asked(1, "a.rs"),
            asked(2, "other.rs"),
            intent(7, 1, "a.rs"),
            intent(8, 2, "other.rs"),
            returned(8, "not this one\n"),
            returned(7, "fn a() {}\nfn b() {}\n"),
            Line::Applied(Event::ModelText {
                agent: AgentId(1),
                text: "two ".into(),
            }),
            Line::Applied(Event::ModelText {
                agent: AgentId(1),
                text: "functions\n".into(),
            }),
        ];
        let text = of(&journal, AgentId(1)).unwrap_or_default();
        assert_eq!(
            text,
            "asked: read a.rs L1-L2\nran: #7 read a.rs\nresult: #7 ok: fn a() {}\n  | fn b() {}\nsaid: two functions\n"
        );
        assert!(!text.contains("other.rs") && !text.contains("not this one"));
        assert_eq!(of(&journal, AgentId(9)), None);
    }

    #[test]
    fn a_refusal_is_the_sites_own_words_and_a_long_result_says_what_it_left() {
        let mut deny = Verdict::pass();
        deny.decision = Decision::Deny.into();
        deny.reason = "no edits for a reviewer".into();
        let long = "x\n".repeat(SHOWN + 3);
        let journal = [
            Line::Applied(Event::Verdict {
                agent: AgentId(1),
                site: Site::PreTool,
                consult: writfold_harness::id::Consult(1),
                call: Some(CallId(3)),
                verdict: deny,
            }),
            intent(4, 1, "big"),
            returned(4, &long),
        ];
        let text = of(&journal, AgentId(1)).unwrap_or_default();
        assert!(text.starts_with("refused: #3 at pre-tool: no edits for a reviewer\n"));
        assert!(text.ends_with("  | [3 lines not shown]\n"), "{text}");
    }
}
