//! The counts, one journal added after another. A number the journals do not
//! hold stays `None`, and is never a zero.
use super::calls::{self, Made};
use crate::journal::{Line, Read};
use std::collections::{BTreeMap, BTreeSet};
use writfold_core::guard::Decision;
use writfold_harness::{
    engine::report::How,
    event::{Command, Cut, Event, View},
    id::{AgentId, CallId, RequestId},
    mock::ScriptedModel,
    site::Site,
    tool::{Coverage, Kind, Status},
};

mod questions;

/// The tools whose names are printed; any other name is a model's or a
/// server's words, and is said as `other`.
const TOOLS: [&str; 15] = [
    "read", "edit", "write", "run", "search", "kb", "skill", "spawn", "mail", "deliver", "publish",
    "commit", "worktree", "web", "ask",
];

pub const ENDED_NON_ZERO: &str = "ended non-zero";

#[derive(Default)]
pub struct Request {
    pub input: Option<u64>,
    pub cached: Option<u64>,
    pub output: Option<u64>,
}

#[derive(Default)]
pub struct Tool {
    pub calls: usize,
    /// The failures by class.
    pub failed: BTreeMap<&'static str, usize>,
    /// Commands that ran and ended non-zero: information, not a failure.
    pub non_zero: usize,
    /// Stopped by you, or cut.
    pub stopped: usize,
    /// No line says what came of it.
    pub open: usize,
    /// Bytes of each result.
    pub sizes: Vec<usize>,
    /// Results that left part out.
    pub partial: usize,
}

impl Tool {
    pub fn failures(&self) -> usize {
        self.failed.values().sum()
    }
}

#[derive(Default)]
pub struct Right {
    pub asked: usize,
    pub once: usize,
    pub session: usize,
    pub refused: usize,
    pub open: usize,
    /// Calls a mode held this right for without asking.
    pub held: usize,
}

#[derive(Default)]
pub struct Tally {
    pub sessions: usize,
    pub unread: usize,
    /// The sessions each build wrote in (#1587).
    pub versions: BTreeMap<String, usize>,
    pub turns: usize,
    /// Seconds between the main agent's requests, where any was recorded.
    pub seconds: Option<u64>,
    /// By agent: 0 is main. With several sessions every child is 1.
    pub agents: BTreeMap<u32, Vec<Request>>,
    /// The tokens in of each session's first request.
    pub first: Vec<u64>,
    pub tools: BTreeMap<&'static str, Tool>,
    pub with_calls: usize,
    pub all_failed: usize,
    pub repeated: usize,
    pub reread: usize,
    pub rights: BTreeMap<&'static str, Right>,
    /// Whether any line names what a mode held without asking.
    pub held_recorded: bool,
    pub answered: usize,
    pub out_of_requests: usize,
    pub interrupted: usize,
    pub failed: usize,
    pub unrecorded: usize,
    /// Ends a stop rule held back.
    pub held_back: usize,
    /// Of each cut: items dropped and kept, and the tokens in before it.
    pub cuts: Vec<(usize, usize, Option<u64>)>,
    pub unmatched_calls: usize,
    pub strays: usize,
}

fn named(tool: &str) -> &'static str {
    (TOOLS.iter())
        .find(|known| **known == tool)
        .copied()
        .unwrap_or("other")
}

/// The class of a call that failed, or [`ENDED_NON_ZERO`]; none where it
/// did not fail. `asked` says how the operator was answered.
fn class(made: &Made<'_>, by: &Refusals) -> Option<&'static str> {
    let release = made.release?;
    let text = made.outcome.map_or("", |outcome| outcome.text.as_str());
    // A command that ran and ended non-zero is a result like any other.
    let ran = made.tool == "run" && matches!(release.how, How::Result(_));
    if ran && ended_non_zero(text) {
        return Some(ENDED_NON_ZERO);
    }
    Some(match release.how {
        How::Result(Status::Ok) | How::Stopped | How::Cut => return None,
        How::Result(Status::Lost) => "outcome lost",
        How::Refused => by.of(release.call),
        How::Result(Status::Error) => of_text(made.tool, text),
    })
}

/// The class a result's own words name. Each is held by a run of the real
/// tool (`tests/count.rs`), so a reworded result fails there.
fn of_text(tool: &str, text: &str) -> &'static str {
    let first = text.lines().next().unwrap_or_default();
    let edit = matches!(tool, "edit" | "write");
    if edit && first.contains("`before` occurs 0 times") {
        "edit: no match"
    } else if edit && first.contains("`before` occurs") {
        "edit: more than one match"
    } else if edit && (first.contains("has not read") || first.contains("changed since this")) {
        "edit: not read first"
    } else if tool == "read" && first.contains("is not a file in the work tree") {
        "not there"
    } else if tool == "run" && text.contains("timed out") {
        "timeout"
    } else {
        "unknown"
    }
}

fn ended_non_zero(text: &str) -> bool {
    let mut words = text.split_whitespace();
    words.next() == Some("exit") && words.next().is_some_and(|code| code != "0")
}

/// Who refused a call.
#[derive(Default)]
struct Refusals {
    rule: BTreeSet<CallId>,
    operator: BTreeSet<CallId>,
    /// An answer whose question is not known: a refusal is then not told
    /// apart.
    lost: bool,
}

impl Refusals {
    fn of(&self, call: CallId) -> &'static str {
        if self.operator.contains(&call) {
            "refused by you"
        } else if self.rule.contains(&call) {
            "refused by a rule"
        } else if self.lost {
            "refused, by whom not recorded"
        } else {
            "refused by the harness"
        }
    }
}

impl Tally {
    pub fn add(&mut self, read: &Read) {
        self.sessions = self.sessions.saturating_add(1);
        for version in crate::journal::stamp::said(&read.builds) {
            let sessions = self.versions.entry(version).or_default();
            *sessions = sessions.saturating_add(1);
        }
        let asked = questions::of(read);
        let mut refusals = Refusals {
            lost: asked.lost,
            ..Refusals::default()
        };
        self.requests(read);
        self.turns(read);
        for event in &read.events {
            if let Event::Verdict {
                site: Site::PreTool | Site::Publish | Site::Deliver,
                call: Some(call),
                verdict,
                ..
            } = event
                && verdict.decision == Decision::Deny
            {
                refusals.rule.insert(*call);
            }
        }
        for one in &asked.asked {
            let right = self.rights.entry(one.right).or_default();
            right.asked = right.asked.saturating_add(1);
            let cell = match one.answer {
                questions::Given::Once => &mut right.once,
                questions::Given::Session => &mut right.session,
                questions::Given::Refused => &mut right.refused,
                questions::Given::None => &mut right.open,
            };
            *cell = cell.saturating_add(1);
            if matches!(one.answer, questions::Given::Refused) {
                refusals.operator.extend(one.call);
            }
        }
        self.calls(read, &refusals);
    }

    fn calls(&mut self, read: &Read, refusals: &Refusals) {
        let matched = calls::of(read);
        self.strays = self.strays.saturating_add(matched.strays);
        let changes = changes(read);
        // Of each request: its calls, and those of them that failed.
        let mut batches: BTreeMap<(AgentId, usize), (usize, usize)> = BTreeMap::new();
        let mut failed_before: BTreeSet<(AgentId, &str, &str)> = BTreeSet::new();
        // What was read, and the row it was read at.
        let mut read_at: BTreeMap<(AgentId, &str), usize> = BTreeMap::new();
        for made in &matched.calls {
            let class = class(made, refusals);
            let bad = class.is_some_and(|class| class != ENDED_NON_ZERO);
            for right in made.held {
                self.held_recorded = true;
                let right = self.rights.entry(questions::right(right)).or_default();
                right.held = right.held.saturating_add(1);
            }
            if made.host {
                continue;
            }
            let tool = self.tools.entry(named(made.tool)).or_default();
            tool.calls = tool.calls.saturating_add(1);
            match (class, made.release.map(|release| release.how)) {
                (Some(ENDED_NON_ZERO), _) => tool.non_zero = tool.non_zero.saturating_add(1),
                (Some(class), _) => {
                    let of = tool.failed.entry(class).or_default();
                    *of = of.saturating_add(1);
                }
                (None, Some(How::Stopped | How::Cut)) => {
                    tool.stopped = tool.stopped.saturating_add(1);
                }
                (None, None) => {
                    tool.open = tool.open.saturating_add(1);
                    self.unmatched_calls = self.unmatched_calls.saturating_add(1);
                }
                (None, Some(_)) => {}
            }
            if let Some(outcome) = made.outcome {
                tool.sizes.push(outcome.text.len());
                if matches!(outcome.receipt.coverage, Coverage::Partial { .. }) {
                    tool.partial = tool.partial.saturating_add(1);
                }
            }
            if made.request > 0 {
                let batch = batches.entry((made.agent, made.request)).or_default();
                batch.0 = batch.0.saturating_add(1);
                batch.1 = batch.1.saturating_add(usize::from(bad));
            }
            let what = (made.agent, made.tool, made.args);
            if failed_before.contains(&what) {
                self.repeated = self.repeated.saturating_add(1);
            }
            if bad {
                failed_before.insert(what);
            }
            if made.tool == "read"
                && made
                    .release
                    .is_some_and(|r| r.how == How::Result(Status::Ok))
            {
                let key = (made.agent, made.args);
                let unchanged = (read_at.get(&key))
                    .is_some_and(|then| changes.range(*then..made.at).next().is_none());
                self.reread = self.reread.saturating_add(usize::from(unchanged));
                read_at.insert(key, made.at);
            }
        }
        self.with_calls = self.with_calls.saturating_add(batches.len());
        let all = batches.values().filter(|(calls, bad)| calls == bad).count();
        self.all_failed = self.all_failed.saturating_add(all);
    }

    fn requests(&mut self, read: &Read) {
        let mut first = true;
        for event in &read.events {
            let Event::ModelUsage { agent, used, .. } = event else {
                continue;
            };
            // Children of two sessions share their numbers.
            let number = match self.sessions {
                1 => agent.0,
                _ => u32::from(*agent != AgentId::MAIN),
            };
            if *agent == AgentId::MAIN {
                if std::mem::take(&mut first) {
                    self.first.extend(used.input);
                }
                if let Some(after) = used.after {
                    let sum = self.seconds.unwrap_or(0).saturating_add(after);
                    self.seconds = Some(sum);
                }
            }
            self.agents.entry(number).or_default().push(Request {
                input: used.input,
                cached: used.cached,
                output: used.output,
            });
        }
    }

    /// How each turn of main ended: its last word before the next prompt.
    fn turns(&mut self, read: &Read) {
        #[derive(Clone, Copy)]
        enum End {
            Unrecorded,
            Answered,
            Interrupted,
            Failed,
            OutOfRequests,
        }
        let mut turn: Option<End> = None;
        let mut size = None;
        let close = |tally: &mut Tally, end: Option<End>| {
            let cell = match end {
                None => return,
                Some(End::Unrecorded) => &mut tally.unrecorded,
                Some(End::Answered) => &mut tally.answered,
                Some(End::Interrupted) => &mut tally.interrupted,
                Some(End::Failed) => &mut tally.failed,
                Some(End::OutOfRequests) => &mut tally.out_of_requests,
            };
            *cell = cell.saturating_add(1);
        };
        for row in &read.rows {
            let event = match row {
                Line::Applied(event) => event,
                // It stands after the event that ended the turn.
                Line::OutOfRequests(_) => {
                    turn = turn.map(|_| End::OutOfRequests);
                    continue;
                }
                _ => continue,
            };
            match event {
                Event::Prompt { agent, .. } if *agent == AgentId::MAIN => {
                    close(self, turn.replace(End::Unrecorded));
                    self.turns = self.turns.saturating_add(1);
                }
                Event::ModelDone { agent } if *agent == AgentId::MAIN => {
                    turn = turn.map(|_| End::Answered);
                }
                Event::Interrupt { agent } if *agent == AgentId::MAIN => {
                    turn = turn.map(|_| End::Interrupted);
                }
                Event::ModelFailed { agent, .. } if *agent == AgentId::MAIN => {
                    turn = turn.map(|_| End::Failed);
                }
                Event::ModelUsage { agent, used, .. } if *agent == AgentId::MAIN => {
                    size = used.input;
                }
                Event::Verdict {
                    site: Site::Stop,
                    verdict,
                    ..
                } if verdict.decision == Decision::Deny => {
                    self.held_back = self.held_back.saturating_add(1);
                }
                Event::Cut {
                    cut: Cut::Done { dropped, kept, .. },
                    ..
                } => self.cuts.push((*dropped, *kept, size)),
                _ => {}
            }
        }
        close(self, turn);
    }
}

/// The rows after which a file read before may hold something else, or the
/// model may no longer have it: a write or a command that was run, a prompt
/// (you may have edited meanwhile) and a cut.
fn changes(read: &Read) -> BTreeSet<usize> {
    (read.rows.iter().enumerate())
        .filter(|(_, row)| match row {
            Line::Released(release) => {
                !matches!(release.how, How::Refused)
                    && matches!(
                        release.kind,
                        Kind::Write | Kind::Shell | Kind::Commit | Kind::Worktree
                    )
            }
            Line::Applied(Event::Prompt { .. } | Event::Cut { .. }) => true,
            _ => false,
        })
        .map(|(at, _)| at)
        .collect()
}
