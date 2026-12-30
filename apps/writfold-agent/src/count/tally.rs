//! The counts, one journal added after another. A number the journals do not
//! hold stays `None`, and is never a zero.
use super::calls::{self, Made};
use crate::journal::{Line, Read};
use std::collections::{BTreeMap, BTreeSet};
use writfold_core::guard::Decision;
use writfold_harness::{
    did::Did,
    engine::report::How,
    event::{Command, Event, Reply, View},
    id::{AgentId, CallId, RequestId},
    mock::ScriptedModel,
    site::Site,
    tool::{Coverage, Kind, Outcome, ResultClass, Status},
};

mod questions;
mod turns;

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
    /// A cut's summary.
    pub summary: bool,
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
pub struct NotCounted {
    /// The journals that could not be read: each file's name and why.
    pub refused: Vec<(String, String)>,
    pub unmatched_calls: usize,
    pub strays: usize,
    pub skipped_unknown: usize,
}

#[derive(Default)]
pub struct Tally {
    pub sessions: usize,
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
    /// Calls refused by the sandbox, when recorded via result `class` (#1514).
    pub sandbox_refusals: Option<usize>,
    pub answered: usize,
    pub out_of_requests: usize,
    /// Answered with the turn's last request, in a journal with no line.
    pub at_allowance: usize,
    pub interrupted: usize,
    pub failed: usize,
    pub unrecorded: usize,
    /// Ends a stop rule held back.
    pub held_back: usize,
    /// Of each cut: items dropped and kept, and the tokens in before it.
    pub cuts: Vec<(usize, usize, Option<u64>)>,
    pub not_counted: NotCounted,
}

fn named(tool: &str) -> &'static str {
    (TOOLS.iter())
        .find(|known| **known == tool)
        .copied()
        .unwrap_or("other")
}

/// The class of a call that failed, or [`ENDED_NON_ZERO`]; none where it
/// did not fail. Reads the closed `class` written on the journal line first
/// (#1514), falling back to text heuristics only for older journals.
fn class(made: &Made<'_>, by: &Refusals) -> Option<&'static str> {
    let release = made.release?;
    if let Some(recorded) = made.class {
        return match (recorded, release.how) {
            (ResultClass::Ok, _) | (_, How::Stopped | How::Cut) => None,
            (ResultClass::NonzeroExit, _) => Some(ENDED_NON_ZERO),
            (ResultClass::EditNoMatch, _) => Some("edit: no match"),
            (ResultClass::EditAmbiguous, _) => Some("edit: more than one match"),
            (ResultClass::EditUnread, _) => Some("edit: not read first"),
            (ResultClass::EditStale, _) => Some("edit: stale"),
            (ResultClass::NotFound, _) => Some("not there"),
            (ResultClass::Timeout, _) => Some("timeout"),
            (ResultClass::SandboxDenied, _) => Some("sandbox denied"),
            (ResultClass::RefusedRule, _) => Some("refused by a rule"),
            (ResultClass::RefusedOperator, _) => Some("refused by you"),
            (ResultClass::OtherError, How::Refused) => Some(by.of(release.call)),
            (ResultClass::OtherError, How::Result(Status::Lost)) => Some("outcome lost"),
            (ResultClass::OtherError, _) => Some("unknown"),
        };
    }
    let text = made.outcome.map_or("", |outcome| outcome.text.as_str());
    // A command that ran and ended non-zero is a result like any other.
    let ran = made.tool == "run" && matches!(release.how, How::Result(_));
    if ran && made.outcome.is_some_and(ended_non_zero) {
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

/// Whether the command ended otherwise than with 0, whatever it printed
/// first. A result that says nothing of what it did is read by its words.
fn ended_non_zero(outcome: &Outcome) -> bool {
    let timed_out = |did: &Did| matches!(did, Did::TimedOut { .. });
    if outcome.did.is_empty() {
        let mut words = outcome.text.split_whitespace();
        return words.next() == Some("exit") && words.next().is_some_and(|code| code != "0");
    }
    !outcome.did.iter().any(timed_out)
        && (outcome.did.iter()).any(|did| matches!(did, Did::Exit(code) if *code != Some(0)))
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
        self.not_counted.skipped_unknown = self
            .not_counted
            .skipped_unknown
            .saturating_add(read.skipped_unknown);
        if read.contract.is_some_and(|c| c >= 1) || !read.classes.is_empty() {
            self.sandbox_refusals.get_or_insert(0);
        }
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
        turns::count(self, read);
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
        self.not_counted.strays = self.not_counted.strays.saturating_add(matched.strays);
        let changes = changes(read);
        // Of each request: its calls, and those of them that failed.
        let mut batches: BTreeMap<(AgentId, usize), (usize, usize)> = BTreeMap::new();
        let mut failed_before: BTreeSet<(AgentId, &str, &str)> = BTreeSet::new();
        // What was read, and the row it was read at.
        let mut read_at: BTreeMap<(AgentId, &str), usize> = BTreeMap::new();
        for made in &matched.calls {
            let class = class(made, refusals);
            let bad = class.is_some_and(|class| class != ENDED_NON_ZERO);
            if made.class == Some(ResultClass::SandboxDenied) {
                let count = self.sandbox_refusals.get_or_insert(0);
                *count = count.saturating_add(1);
            }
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
                    self.not_counted.unmatched_calls =
                        self.not_counted.unmatched_calls.saturating_add(1);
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
        for (agent, reply) in read.events.iter().filter_map(Reply::of) {
            let Reply::Answered { used, summary } = reply else {
                continue;
            };
            // Children of two sessions share their numbers.
            let number = match self.sessions {
                1 => agent.0,
                _ => u32::from(agent != AgentId::MAIN),
            };
            if agent == AgentId::MAIN && !summary {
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
                summary,
            });
        }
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
