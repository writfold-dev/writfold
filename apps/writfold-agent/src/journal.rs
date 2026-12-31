//! The session journal on disk (#470, #1406, #920, #1514): append-only JSONL
//! under the repository's private Git directory (`<git-dir>/writfold/journal/`),
//! outside the KB and every tracked root, never shared.
mod appended;
pub mod change;
mod children;
mod codec;
mod compaction;
pub mod compose;
pub mod contract;
mod decode;
mod decode_host;
pub mod external;
pub mod fate;
pub mod given;
mod goal;
pub mod log;
mod operator;
mod outcome;
pub mod picture;
mod planned;
mod read;
mod released;
mod reporting;
mod setup;
mod shows;
pub mod stamp;
pub(crate) mod stated;
mod stood;
pub mod stream;
mod tasks;
#[cfg(test)]
mod tests;
pub mod time;
mod told;
pub mod transcript;
mod wants;
pub mod withhold;
mod work;

pub use appended::{append_abandoned, append_cleared, append_reconciled};
pub(crate) use codec::mode_name;
pub use decode::Line;
pub use log::is_locked;
pub use read::{Read, peek, read, view};
pub use stood::Stood;

use log::lock;
#[cfg(test)]
use read::judged;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::Read as _;
use std::panic::Location;
use std::path::{Path, PathBuf};
use writfold_core::guard::Decision;
use writfold_harness::{
    event::{Answer, Event, Released},
    id::{AgentId, CallId, RequestId},
    port::Journal,
    tool::{Allowed, Call, Outcome, ResultClass},
};

/// Where the journal of `session` lives, given the private Git directory.
pub fn path(git_dir: &Path, session: &str) -> PathBuf {
    git_dir
        .join("writfold")
        .join("journal")
        .join(format!("session-{session}.jsonl"))
}

/// In-memory tracking kept by `FileJournal` for chunk deduplication (#920)
/// and failure/refusal classification (#1514).
#[derive(Debug, Default)]
struct Tracker {
    returned: BTreeMap<CallId, Outcome>,
    chunks: BTreeMap<CallId, String>,
    pending_classes: BTreeMap<CallId, ResultClass>,
    rule_refused: BTreeSet<CallId>,
    asked_call: BTreeMap<RequestId, CallId>,
    operator_refused: BTreeSet<CallId>,
}

/// An open journal, appended to.
#[derive(Debug)]
pub struct FileJournal {
    log: log::Log,
    released: Vec<writfold_harness::engine::report::Release>,
    stood: Option<Stood>,
    goal: crate::goal::Shared,
    tracker: Tracker,
    clock: fn() -> u64,
}

/// Why a journal was not opened or could not be read.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Refused {
    Held,
    Damaged(usize, String),
    RequiresContract {
        line: usize,
        required: Option<u64>,
        kind: String,
    },
    Unreadable(String),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::Held => out.write_str("open in another terminal"),
            Refused::Damaged(line, _) => write!(out, "the journal is damaged at line {line}"),
            Refused::RequiresContract {
                line,
                required: Some(req),
                ..
            } => write!(out, "line {line} requires contract {req}"),
            Refused::RequiresContract {
                line,
                required: None,
                ..
            } => write!(out, "line {line} requires a newer contract"),
            Refused::Unreadable(why) => out.write_str(why),
        }
    }
}

impl FileJournal {
    /// Open `at` for appending, creating it and its directory, and hold it
    /// for as long as this lives.
    pub fn open(at: &Path) -> Result<(Self, Option<Read>), Refused> {
        let cannot = |why: std::io::Error| Refused::Unreadable(format!("{}: {why}", at.display()));
        if let Some(dir) = at.parent() {
            std::fs::create_dir_all(dir).map_err(cannot)?;
        }
        let made = !at.exists();
        let mut file = (OpenOptions::new().create(true).read(true).append(true))
            .open(at)
            .map_err(cannot)?;
        let held = !lock(&file).map_err(cannot)?;
        let mut bytes = Vec::new();
        if !held {
            file.read_to_end(&mut bytes).map_err(cannot)?;
        }
        let (read, whole) = read::judged(&bytes, held)?;
        if read.torn {
            let whole = u64::try_from(whole).unwrap_or(u64::MAX);
            file.set_len(whole).map_err(cannot)?;
            file.sync_data().map_err(cannot)?;
        }
        let released = (read.rows.iter())
            .filter_map(|row| match row {
                Line::Released(release) => Some(*release),
                _ => None,
            })
            .collect();
        let next_seq = read
            .last_seq
            .unwrap_or(u64::try_from(read.rows.len()).unwrap_or(0))
            .saturating_add(1);
        let external_ids = external::known_ids(&read.rows);
        let journal = FileJournal {
            log: log::Log::over_with(file, next_seq, external_ids),
            released,
            stood: read.stood().cloned(),
            goal: crate::goal::Shared::default(),
            tracker: Tracker::default(),
            clock: time::now_secs,
        };
        Ok((journal, (!made).then_some(read)))
    }

    #[cfg(test)]
    pub(crate) fn full() -> std::io::Result<Self> {
        Ok(Self::over(
            OpenOptions::new().append(true).open("/dev/full")?,
        ))
    }

    #[cfg(test)]
    fn over(file: std::fs::File) -> Self {
        FileJournal {
            log: log::Log::over(file),
            released: Vec::new(),
            stood: None,
            goal: crate::goal::Shared::default(),
            tracker: Tracker::default(),
            clock: time::now_secs,
        }
    }

    pub fn stand(&mut self, now: Stood) -> Result<(), String> {
        if self.stood.as_ref() == Some(&now) {
            return Ok(());
        }
        self.write(&now.encode(), false)?;
        self.stood = Some(now);
        Ok(())
    }

    pub fn hears(&mut self, goal: crate::goal::Shared) {
        self.goal = goal;
    }

    pub fn report_sending(&mut self, id: &str, digest: &str) -> Result<(), String> {
        self.write(&reporting::encode(id, digest), true)
    }

    pub fn close_change(&mut self, call: CallId) -> Result<(), String> {
        self.write(&change::encode_closed(call), true)
    }

    pub fn broke(&mut self) -> Option<&'static Location<'static>> {
        self.log.broke()
    }

    pub fn log(&self) -> log::Log {
        self.log.clone()
    }

    #[track_caller]
    fn write(&mut self, line: &Value, sync: bool) -> Result<(), String> {
        self.log.write(line, sync)
    }

    fn refusal_class(&self, call: CallId) -> ResultClass {
        if self.tracker.operator_refused.contains(&call) {
            ResultClass::RefusedOperator
        } else if self.tracker.rule_refused.contains(&call) {
            ResultClass::RefusedRule
        } else {
            ResultClass::OtherError
        }
    }
}

impl Journal for FileJournal {
    fn applied(&mut self, event: &Event) -> Result<(), String> {
        let mut line = match event {
            Event::ToolReturned { call, outcome } => {
                let chunks = self.tracker.chunks.remove(call);
                let class = self
                    .tracker
                    .pending_classes
                    .remove(call)
                    .unwrap_or_else(|| ResultClass::default_for(outcome));
                outcome::encode_returned(*call, outcome, chunks.as_deref(), class)
            }
            _ => codec::applied(event),
        };
        if time::should_stamp(event)
            && let Value::Object(map) = &mut line
        {
            map.insert("at".to_owned(), json!(time::format_utc((self.clock)())));
        }
        self.write(&line, false)?;
        self.goal.applied(event);
        match event {
            Event::ToolOutput { call, chunk } => {
                self.tracker
                    .chunks
                    .entry(*call)
                    .or_default()
                    .push_str(chunk);
            }
            Event::ToolReturned { call, outcome } => {
                self.tracker.returned.insert(*call, outcome.clone());
            }
            Event::Verdict {
                call: Some(call),
                verdict,
                ..
            } if verdict.decision == Decision::Deny => {
                self.tracker.rule_refused.insert(*call);
            }
            Event::OperatorAnswer {
                request,
                answer: Answer::Refuse,
                ..
            } => {
                if let Some(&call) = self.tracker.asked_call.get(request) {
                    self.tracker.operator_refused.insert(call);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn given(&mut self, agent: AgentId, released: &[Released]) -> Result<(), String> {
        for one in released {
            let line = given::encode(
                agent,
                one,
                |call| self.tracker.returned.get(&call).cloned(),
                |call| self.refusal_class(call),
            );
            if let Some(line) = line {
                self.write(&line, false)?;
            }
            if let Released::Result { call, .. } | Released::Attached { call, .. } = one {
                self.tracker.returned.remove(call);
            }
        }
        Ok(())
    }

    fn intent(&mut self, call: &Call, held: &Allowed) -> Result<(), String> {
        self.write(&codec::intent(call, held), true)
    }

    fn released(
        &mut self,
        release: &writfold_harness::engine::report::Release,
    ) -> Result<(), String> {
        self.write(&released::encode(release), false)?;
        self.released.push(*release);
        Ok(())
    }

    fn out_of_requests(&mut self, allowance: u64) -> Result<(), String> {
        let line = json!({"out_of_requests": allowance});
        self.write(&line, false)
    }

    fn mail_fate(
        &mut self,
        id: &str,
        outcome: writfold_harness::bus::MailFate,
        reason: Option<&str>,
    ) -> Result<(), String> {
        self.log.fate(&fate::Fate {
            id: id.to_owned(),
            outcome: outcome.into(),
            reason: reason.map(str::to_owned),
        })
    }

    fn result_class(&mut self, call: CallId, class: ResultClass) {
        self.tracker.pending_classes.insert(call, class);
    }

    fn asked(
        &mut self,
        request: RequestId,
        agent: AgentId,
        call: CallId,
        right: &str,
    ) -> Result<(), String> {
        self.tracker.asked_call.insert(request, call);
        self.write(&outcome::encode_asked(request, agent, call, right), false)
    }

    fn compose_look(
        &mut self,
        call: CallId,
        agent: AgentId,
        look: &writfold_harness::port::ComposeLook,
    ) -> Result<(), String> {
        self.write(&compose::encode(call, agent, look), false)
    }

    fn counts(
        &self,
        agent: writfold_harness::id::AgentId,
    ) -> writfold_harness::engine::report::Tally {
        writfold_harness::engine::report::fold(&self.released, agent)
    }
}

pub fn is_gate_run(tool: &str, subject: &str) -> bool {
    let mut words = subject.split_whitespace();
    tool == "kb" && words.next() == Some("gate") && words.next() == Some("run")
}
