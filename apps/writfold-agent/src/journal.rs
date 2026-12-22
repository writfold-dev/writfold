//! The session journal on disk (#470): append-only JSONL under the
//! repository's private Git directory (`<git-dir>/writfold/journal/`),
//! outside the KB and every tracked root, never shared.
//!
//! Every event the engine applies is appended; before a call runs its
//! intent is appended and the file synced, so a crash after that point
//! leaves the call *uncertain*, never forgotten (`spec/HarnessJournal.tla`).
//! A write that fails leaves the journal incomplete for good: every later
//! intent is refused, so nothing runs that the journal would not show.
mod codec;
mod decode;
mod released;
mod setup;
#[cfg(test)]
mod tests;
mod told;
pub mod transcript;

pub use decode::Line;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use writfold_harness::{event::Event, id::CallId, port::Journal, tool::Call};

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
    let mut bytes = serde_json::json!({"reconciled": {"call": call.0, "receipt": receipt}})
        .to_string()
        .into_bytes();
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
    file: File,
    broken: Option<String>,
    /// The released lines in this file, which the manifest counts.
    released: Vec<writfold_harness::engine::report::Release>,
}

impl FileJournal {
    /// Open `at` for appending, creating it and its directory.
    pub fn open(at: &Path) -> Result<Self, String> {
        if let Some(dir) = at.parent() {
            std::fs::create_dir_all(dir).map_err(|why| format!("{}: {why}", dir.display()))?;
        }
        // A resumed session counts from what its journal already holds.
        let held = at.is_file().then(|| read(at)).transpose()?.flatten();
        let released = held
            .map(|old| {
                (old.rows.iter())
                    .filter_map(|row| match row {
                        Line::Released(release) => Some(*release),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let file = (OpenOptions::new().create(true).append(true))
            .open(at)
            .map_err(|why| format!("{}: {why}", at.display()))?;
        Ok(FileJournal {
            file,
            broken: None,
            released,
        })
    }

    fn write(&mut self, line: &serde_json::Value, sync: bool) -> Result<(), String> {
        if let Some(why) = &self.broken {
            return Err(format!("an earlier write failed: {why}"));
        }
        let mut bytes = line.to_string().into_bytes();
        bytes.push(b'\n');
        let written = self
            .file
            .write_all(&bytes)
            .and_then(|()| if sync { self.file.sync_data() } else { Ok(()) });
        written.map_err(|why| {
            let why = why.to_string();
            self.broken = Some(why.clone());
            why
        })
    }
}

impl Journal for FileJournal {
    fn applied(&mut self, event: &Event) -> Result<(), String> {
        self.write(&codec::applied(event), false)
    }

    fn intent(&mut self, call: &Call) -> Result<(), String> {
        // The sync covers every line before it: the journal is appended in order.
        self.write(&codec::intent(call), true)
    }

    fn released(
        &mut self,
        release: &writfold_harness::engine::report::Release,
    ) -> Result<(), String> {
        self.write(&released::encode(release), false)?;
        self.released.push(*release);
        Ok(())
    }

    fn counts(
        &self,
        agent: writfold_harness::id::AgentId,
    ) -> writfold_harness::engine::report::Tally {
        writfold_harness::engine::report::fold(&self.released, agent)
    }
}

/// A journal read back.
#[derive(Debug, Default)]
pub struct Read {
    pub events: Vec<Event>,
    /// Each journaled intent: the call, its tool and subject.
    pub intents: Vec<(CallId, String, String)>,
    /// Every line in the order it was written, so a reader can tell what
    /// an agent did before what (the transcript of #527).
    pub rows: Vec<Line>,
    /// The last line was cut short by a crash and was left out.
    pub torn: bool,
}

/// Read the journal at `at`. `Ok(None)` when there is none. A line that
/// does not parse anywhere but at the very end makes the whole history
/// unknown: the journal is damaged, and resume refuses to guess.
pub fn read(at: &Path) -> Result<Option<Read>, String> {
    let text = match std::fs::read_to_string(at) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(why) => return Err(format!("{}: {why}", at.display())),
    };
    let mut read = Read::default();
    let whole = text.ends_with('\n');
    let rows: Vec<&str> = text.lines().collect();
    for (at_row, raw) in rows.iter().enumerate() {
        let last = at_row + 1 == rows.len();
        match decode::line(raw) {
            Ok(line) => {
                match &line {
                    Line::Applied(event) => read.events.push(event.clone()),
                    Line::Released(_) | Line::Reconciled { .. } => {}
                    Line::Intent {
                        call,
                        tool,
                        subject,
                        ..
                    } => read.intents.push((*call, tool.clone(), subject.clone())),
                }
                read.rows.push(line);
            }
            // A crash mid-write leaves at most the last line unfinished.
            Err(_) if last && !whole => read.torn = true,
            Err(why) => return Err(format!("damaged at line {}: {why}", at_row + 1)),
        }
    }
    Ok(Some(read))
}
