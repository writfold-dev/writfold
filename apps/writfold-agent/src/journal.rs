//! The session journal on disk (#470): append-only JSONL under the
//! repository's private Git directory (`<git-dir>/writfold/journal/`),
//! outside the KB and every tracked root, never shared.
//!
//! Every event the engine applies is appended; before a call runs its
//! intent is appended and the file synced, so a crash after that point
//! leaves the call *uncertain*, never forgotten (`spec/HarnessJournal.tla`).
//! A write that fails leaves the journal incomplete for good: every later
//! intent is refused, so nothing runs that the journal would not show.
//!
//! A session holds an exclusive lock on its journal for its whole life
//! (#849): the kernel's, on the open file, so a killed process leaves none.
//! Whether the file may be opened is the proved `native::session::opening`;
//! a line a crash cut short is cut off before anything is appended, or the
//! next line would run on from it and damage the journal.
mod children;
mod codec;
mod compaction;
mod decode;
pub mod given;
mod goal;
mod operator;
mod planned;
mod released;
mod reporting;
mod setup;
mod shows;
pub mod stamp;
pub(crate) mod stated;
mod stood;
#[cfg(test)]
mod tests;
mod told;
pub mod transcript;
mod wants;
mod work;

pub(crate) use codec::mode_name;
pub use decode::Line;
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Read as _, Write};
use std::panic::Location;
use std::path::{Path, PathBuf};
pub use stood::Stood;
use writfold_core::native::session::{Opening, opening};
use writfold_harness::{
    event::{Event, Released},
    id::{AgentId, CallId},
    port::Journal,
    tool::{Allowed, Call, Outcome},
};

/// Where the journal of `session` lives, given the private Git directory.
pub fn path(git_dir: &Path, session: &str) -> PathBuf {
    git_dir
        .join("writfold")
        .join("journal")
        .join(format!("session-{session}.jsonl"))
}

/// Append one line the host wrote itself (#456): a call that resume
/// reconciled to the receipt its gate filed. One whole write.
pub fn append_reconciled(at: &Path, call: CallId, receipt: &str) -> Result<(), String> {
    append(
        at,
        &serde_json::json!({"reconciled": {"call": call.0, "receipt": receipt}}),
    )
}

/// The same for a call whose attempt the operator recorded as failed
/// (#1542). A binary from before this line refuses a journal that holds it.
pub fn append_abandoned(at: &Path, call: CallId) -> Result<(), String> {
    append(at, &serde_json::json!({"abandoned": {"call": call.0}}))
}

/// The operator cleared an uncertain call, having looked (#1555): which
/// call, and who answered.
pub fn append_cleared(at: &Path, call: CallId) -> Result<(), String> {
    let line = serde_json::json!({"cleared": {"call": call.0, "by": "operator"}});
    append(at, &line)
}

fn append(at: &Path, line: &serde_json::Value) -> Result<(), String> {
    let mut bytes = line.to_string().into_bytes();
    bytes.push(b'\n');
    let mut file = OpenOptions::new()
        .append(true)
        .open(at)
        .map_err(|why| format!("{}: {why}", at.display()))?;
    file.write_all(&bytes)
        .and_then(|()| file.sync_data())
        .map_err(|why| format!("{}: {why}", at.display()))
}

/// An open journal, appended to.
#[derive(Debug)]
pub struct FileJournal {
    file: Locked,
    broken: Option<String>,
    /// Where the write that broke it was asked for, until it is taken.
    failed: Option<&'static Location<'static>>,
    /// The released lines in this file, which the manifest counts.
    released: Vec<writfold_harness::engine::report::Release>,
    /// Where the session last said it stood.
    stood: Option<Stood>,
    /// The session's goal, which hears the operator's picks from the events.
    goal: crate::goal::Shared,
    /// What this process wrote on `returned` lines and has not yet given.
    returned: std::collections::BTreeMap<CallId, Outcome>,
}

/// Why a journal was not opened.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Refused {
    /// Another process has it open.
    Held,
    /// The line with this number, from 1, does not parse, and why.
    Damaged(usize, String),
    /// It could not be read, locked or made.
    Unreadable(String),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::Held => out.write_str("open in another terminal"),
            Refused::Damaged(line, _) => write!(out, "the journal is damaged at line {line}"),
            Refused::Unreadable(why) => out.write_str(why),
        }
    }
}

/// A journal's open file, unlocked when it is let go. Closing it is not
/// enough: a command being started shares every open file until its `exec`,
/// and the lock with them.
#[derive(Debug)]
struct Locked(File);

impl Drop for Locked {
    fn drop(&mut self) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "the lock then goes with the last copy of the file"
        )]
        let _ = self.0.unlock();
    }
}

/// How often a lock is asked for again, 10 ms apart: a list being read in
/// another terminal holds it for an instant.
const TRIES: usize = 20;

/// Take the journal's lock; false when another process holds it.
fn lock(file: &File) -> std::io::Result<bool> {
    for _ in 0..TRIES {
        match file.try_lock() {
            Ok(()) => return Ok(true),
            Err(TryLockError::WouldBlock) => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(TryLockError::Error(why)) => return Err(why),
        }
    }
    Ok(false)
}

impl FileJournal {
    /// Open `at` for appending, creating it and its directory, and hold it
    /// for as long as this lives. What it held is given back; none for a
    /// journal made now.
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
        let (read, whole) = judged(&bytes, held)?;
        if read.torn {
            let whole = u64::try_from(whole).unwrap_or(u64::MAX);
            file.set_len(whole).map_err(cannot)?;
            file.sync_data().map_err(cannot)?;
        }
        // A resumed session counts from what its journal already holds.
        let released = (read.rows.iter())
            .filter_map(|row| match row {
                Line::Released(release) => Some(*release),
                _ => None,
            })
            .collect();
        let journal = FileJournal {
            released,
            stood: read.stood().cloned(),
            ..Self::over(file)
        };
        Ok((journal, (!made).then_some(read)))
    }

    /// A journal that appends to `file`, with nothing in it yet.
    fn over(file: File) -> Self {
        FileJournal {
            file: Locked(file),
            broken: None,
            failed: None,
            released: Vec::new(),
            stood: None,
            goal: crate::goal::Shared::default(),
            returned: std::collections::BTreeMap::new(),
        }
    }

    /// Write where the session stands, when that is not what it last said.
    pub fn stand(&mut self, now: Stood) -> Result<(), String> {
        if self.stood.as_ref() == Some(&now) {
            return Ok(());
        }
        self.write(&now.encode(), false)?;
        self.stood = Some(now);
        Ok(())
    }

    /// Hear the operator's picks for `goal`, from the events applied.
    pub fn hears(&mut self, goal: crate::goal::Shared) {
        self.goal = goal;
    }

    /// Write that the goal was set or ended.
    pub fn goal(&mut self, happened: &crate::goal::Happened) -> Result<(), String> {
        self.write(&goal::encode(happened), true)
    }

    /// Say that a report is about to be sent, on the disk before it is.
    pub fn report_sending(&mut self, id: &str, digest: &str) -> Result<(), String> {
        self.write(&reporting::encode(id, digest), true)
    }

    /// Where the journal first failed to be written, once.
    pub fn broke(&mut self) -> Option<&'static Location<'static>> {
        self.failed.take()
    }

    #[track_caller]
    fn write(&mut self, line: &serde_json::Value, sync: bool) -> Result<(), String> {
        if let Some(why) = &self.broken {
            return Err(format!("an earlier write failed: {why}"));
        }
        let mut bytes = line.to_string().into_bytes();
        bytes.push(b'\n');
        let at = Location::caller();
        let written = self.file.0.write_all(&bytes).and_then(|()| {
            if sync {
                self.file.0.sync_data()
            } else {
                Ok(())
            }
        });
        written.map_err(|why| {
            let why = why.to_string();
            self.broken = Some(why.clone());
            self.failed = Some(at);
            why
        })
    }
}

impl Journal for FileJournal {
    fn applied(&mut self, event: &Event) -> Result<(), String> {
        self.write(&codec::applied(event), false)?;
        self.goal.applied(event);
        if let Event::ToolReturned { call, outcome } = event {
            self.returned.insert(*call, outcome.clone());
        }
        Ok(())
    }

    fn given(&mut self, agent: AgentId, released: &[Released]) -> Result<(), String> {
        for one in released {
            let line = given::encode(agent, one, |call| self.returned.get(&call).cloned());
            if let Some(line) = line {
                self.write(&line, false)?;
            }
            if let Released::Result { call, .. } | Released::Attached { call, .. } = one {
                self.returned.remove(call);
            }
        }
        Ok(())
    }

    fn intent(&mut self, call: &Call, held: &Allowed) -> Result<(), String> {
        // The sync covers every line before it: the journal is appended in order.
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
        let line = serde_json::json!({"out_of_requests": allowance});
        self.write(&line, false)
    }

    fn counts(
        &self,
        agent: writfold_harness::id::AgentId,
    ) -> writfold_harness::engine::report::Tally {
        writfold_harness::engine::report::fold(&self.released, agent)
    }
}

/// Whether an intent's tool and subject are a `kb gate run`: the one kind
/// of call Core's attempt ledger counts, and a resume can reconcile.
pub fn is_gate_run(tool: &str, subject: &str) -> bool {
    let mut words = subject.split_whitespace();
    tool == "kb" && words.next() == Some("gate") && words.next() == Some("run")
}

/// A journal read back.
#[derive(Debug, Default)]
pub struct Read {
    /// The rows that configure a sitting and name no number of requests:
    /// it is from before v0.6.0-dev.91.7 (#1581).
    pub unnumbered: std::collections::BTreeSet<usize>,
    pub events: Vec<Event>,
    /// Each journaled intent: the call, its tool and subject.
    pub intents: Vec<(CallId, String, String)>,
    /// Each call a resume reconciled, with the receipt it named (#456), in
    /// the order written.
    pub reconciled: Vec<(CallId, String)>,
    /// Each call whose attempt the operator recorded as failed (#1542).
    pub abandoned: Vec<CallId>,
    /// Each uncertain call the operator cleared (#1555). The gate runs'
    /// accounting does not read it: clearing closes no attempt.
    pub cleared: Vec<CallId>,
    /// Every line in the order it was written, so a reader can tell what
    /// an agent did before what (the transcript of #527).
    pub rows: Vec<Line>,
    /// The build each start and resume was written by (#1587); none for a
    /// line from before it was said.
    pub builds: Vec<Option<stamp::Build>>,
    /// The last line was cut short by a crash and was left out.
    pub torn: bool,
}

/// The journal's bytes read, and how many of them are whole lines; or why
/// it may not be opened, by the proved [`opening`].
fn judged(bytes: &[u8], held: bool) -> Result<(Read, usize), Refused> {
    let whole = (bytes.iter())
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |last| last.saturating_add(1));
    let (ended, tail) = bytes.split_at(whole);
    let rows: Vec<Result<Line, String>> = (ended.split_inclusive(|byte| *byte == b'\n'))
        .map(|raw| {
            let text = std::str::from_utf8(raw).map_err(|why| why.to_string())?;
            decode::line(text.trim_end_matches('\n'))
        })
        .collect();
    let parsed: Vec<bool> = rows.iter().map(Result::is_ok).collect();
    let torn = match opening(&parsed, !tail.is_empty(), held) {
        Opening::Open => false,
        Opening::Torn => true,
        Opening::Held => return Err(Refused::Held),
        Opening::Damaged(at) => {
            let why = rows.into_iter().nth(at).and_then(Result::err);
            return Err(Refused::Damaged(
                at.saturating_add(1),
                why.unwrap_or_default(),
            ));
        }
    };
    let builds = (ended.split_inclusive(|byte| *byte == b'\n'))
        .filter_map(stamp::on_line)
        .collect();
    let mut read = Read {
        torn,
        builds,
        unnumbered: setup::unnumbered(ended),
        ..Read::default()
    };
    for line in rows.into_iter().flatten() {
        match &line {
            Line::Applied(event) => read.events.push(event.clone()),
            Line::Reconciled { call, receipt } => read.reconciled.push((*call, receipt.clone())),
            Line::Abandoned { call } => read.abandoned.push(*call),
            Line::Cleared { call } => read.cleared.push(*call),
            Line::Released(_)
            | Line::Report(_)
            | Line::Stood(_)
            | Line::Given(_)
            | Line::OutOfRequests(_)
            | Line::Goal(_) => {}
            Line::Intent {
                call,
                tool,
                subject,
                ..
            } => read.intents.push((*call, tool.clone(), subject.clone())),
        }
        read.rows.push(line);
    }
    Ok((read, whole))
}

impl Read {
    /// The calls that are uncertain: journaled as about to run, with no
    /// return, that no resume reconciled and the operator did not abandon.
    /// Every reader asks here, so a call that was settled once is settled
    /// for the next resume and for the list of sessions (#1539, #1542).
    pub fn uncertain(&self) -> Vec<CallId> {
        let calls: Vec<_> = self.intents.iter().map(|(call, ..)| *call).collect();
        let mut over: Vec<_> = self.settled().into_iter().map(|(call, _)| call).collect();
        over.extend(self.given_up());
        writfold_harness::replay::uncertain(&calls, &self.events, &over)
    }

    /// The gate runs with no return whose attempt the operator recorded as
    /// failed. Like a reconciliation, the line counts only for a gate run;
    /// a call that was reconciled to a receipt is not abandoned.
    pub fn given_up(&self) -> Vec<CallId> {
        let gates = (self.intents.iter()).filter(|(_, tool, subject)| is_gate_run(tool, subject));
        let calls: Vec<_> = gates.map(|(call, ..)| *call).collect();
        let filed: Vec<_> = self.settled().into_iter().map(|(call, _)| call).collect();
        let mut open = writfold_harness::replay::uncertain(&calls, &self.events, &filed);
        open.retain(|call| self.abandoned.contains(call));
        open
    }

    /// The calls a resume settled, each with the receipt it named first: the
    /// intent of a gate run with no return, and a reconciliation. Only a
    /// gate run is ever reconciled (#456), so a line that names another
    /// call settles nothing.
    pub fn settled(&self) -> Vec<(CallId, String)> {
        let gates = (self.intents.iter()).filter(|(_, tool, subject)| is_gate_run(tool, subject));
        let calls: Vec<_> = gates.map(|(call, ..)| *call).collect();
        let open = writfold_harness::replay::uncertain(&calls, &self.events, &[]);
        let first = |call: &CallId| self.reconciled.iter().find(|(done, _)| done == call);
        open.iter().filter_map(first).cloned().collect()
    }

    /// The uncertain calls that were cut: their intent lies before the last
    /// resume, so the process that ran them is gone and no return can come
    /// (#1542). A call with no return after it may still be running.
    pub fn cut(&self) -> Vec<CallId> {
        let resumed = |row: &Line| {
            matches!(
                row,
                Line::Applied(Event::Uncertain(writfold_harness::event::Count::Carried))
            )
        };
        let Some(last) = self.rows.iter().rposition(resumed) else {
            return Vec::new();
        };
        let before = |row: &Line| match row {
            Line::Intent { call, .. } => Some(*call),
            _ => None,
        };
        let before: Vec<_> = self.rows.iter().take(last).filter_map(before).collect();
        let mut cut = self.uncertain();
        cut.retain(|call| before.contains(call));
        cut
    }

    /// The goal the journal left open (#1600).
    pub fn goal(&self) -> Option<writfold_harness_view::goal::Stated> {
        let last = self.rows.iter().rev().find_map(|row| match row {
            Line::Goal(happened) => Some(happened),
            _ => None,
        });
        match last {
            Some(crate::goal::Happened::Set { stated, .. }) => Some(stated.clone()),
            Some(crate::goal::Happened::Ended(_)) | None => None,
        }
    }

    /// Where the session stood when it last said so.
    pub fn stood(&self) -> Option<&Stood> {
        self.rows.iter().rev().find_map(|row| match row {
            Line::Stood(stood) => Some(stood),
            _ => None,
        })
    }
}

/// Read the journal at `at` without opening it. `Ok(None)` when there is
/// none. A line that ended and does not parse makes the whole history
/// unknown: the journal is damaged, and resume refuses to guess.
pub fn read(at: &Path) -> Result<Option<Read>, String> {
    view(at).map_err(|why| match why {
        Refused::Damaged(line, why) => format!("damaged at line {line}: {why}"),
        Refused::Unreadable(why) => format!("{}: {why}", at.display()),
        why @ Refused::Held => why.to_string(),
    })
}

/// [`read`] with the refusal as it is: no lock is taken and nothing is
/// written, so a session that runs is not disturbed; a line it is still
/// writing is left out.
pub fn view(at: &Path) -> Result<Option<Read>, Refused> {
    let bytes = match std::fs::read(at) {
        Ok(bytes) => bytes,
        Err(why) if why.kind() == ErrorKind::NotFound => return Ok(None),
        Err(why) => return Err(Refused::Unreadable(why.to_string())),
    };
    judged(&bytes, false).map(|(read, _)| Some(read))
}

/// Read a journal for the list, which opens nothing: refused while another
/// process has it open. A shared lock, let go at once.
pub fn peek(at: &Path) -> Result<Read, Refused> {
    let cannot = |why: std::io::Error| Refused::Unreadable(why.to_string());
    let mut file = Locked(File::open(at).map_err(cannot)?);
    let held = match file.0.try_lock_shared() {
        Ok(()) => false,
        Err(TryLockError::WouldBlock) => true,
        Err(TryLockError::Error(why)) => return Err(cannot(why)),
    };
    let mut bytes = Vec::new();
    if !held {
        file.0.read_to_end(&mut bytes).map_err(cannot)?;
    }
    drop(file);
    judged(&bytes, held).map(|(read, _)| read)
}
