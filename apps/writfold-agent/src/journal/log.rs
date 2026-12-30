//! The open journal as it is appended to: one file, locked, and what broke
//! it, shared by every writer of the session, so a write that fails leaves
//! the journal refused for all of them.
#[cfg(test)]
use super::external::{AppendOutcome, External, encode as encode_external};
use super::goal::encode;
#[cfg(test)]
use super::time;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs::{File, TryLockError};
use std::io::Write as _;
use std::panic::Location;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// How often a lock is asked for again, 10 ms apart: a list being read in
/// another terminal holds it for an instant.
const TRIES: usize = 20;

/// Take the journal's exclusive lock; false when another process holds it.
pub(super) fn lock(file: &File) -> std::io::Result<bool> {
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

/// Whether another process currently holds the exclusive lock on the journal
/// at `at` (i.e. a sitting is actively running, #1082).
pub fn is_locked(at: &Path) -> bool {
    let Ok(file) = File::open(at) else {
        return false;
    };
    let locked = Locked(file);
    matches!(locked.0.try_lock_shared(), Err(TryLockError::WouldBlock))
}

/// A journal's open file, unlocked when it is let go. Closing it is not
/// enough: a command being started shares every open file until its `exec`,
/// and the lock with them.
#[derive(Debug)]
pub(super) struct Locked(pub(super) File);

impl Drop for Locked {
    fn drop(&mut self) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "the lock then goes with the last copy of the file"
        )]
        let _ = self.0.unlock();
    }
}

#[derive(Debug)]
struct Writer {
    file: Locked,
    next_seq: u64,
    external_ids: BTreeSet<String>,
    broken: Option<String>,
    /// Where the write that broke it was asked for, until it is taken.
    failed: Option<&'static Location<'static>>,
}

/// What appends to the session's journal.
#[derive(Clone, Debug)]
pub struct Log(Arc<Mutex<Writer>>);

impl Log {
    #[cfg(test)]
    pub(super) fn over(file: File) -> Self {
        Self::over_with(file, 1, BTreeSet::new())
    }

    pub(super) fn over_with(file: File, next_seq: u64, external_ids: BTreeSet<String>) -> Self {
        Log(Arc::new(Mutex::new(Writer {
            file: Locked(file),
            next_seq: next_seq.max(1),
            external_ids,
            broken: None,
            failed: None,
        })))
    }

    fn writer(&self) -> MutexGuard<'_, Writer> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Where the journal first failed to be written, once.
    pub(super) fn broke(&self) -> Option<&'static Location<'static>> {
        self.writer().failed.take()
    }

    /// Append one line, stamping consecutive `seq` (#1406), synced when `sync`.
    #[track_caller]
    pub(super) fn write(&self, line: &Value, sync: bool) -> Result<(), String> {
        let at = Location::caller();
        let mut writer = self.writer();
        if let Some(why) = &writer.broken {
            return Err(format!("an earlier write failed: {why}"));
        }
        let mut stamped = line.clone();
        if let Value::Object(map) = &mut stamped {
            if let Some(id) = super::external::raw_external_id(line) {
                writer.external_ids.insert(id.to_owned());
            }
            if !map.contains_key("seq") {
                map.insert("seq".to_owned(), json!(writer.next_seq));
            }
            writer.next_seq = writer.next_seq.saturating_add(1);
        }
        let mut bytes = stamped.to_string().into_bytes();
        bytes.push(b'\n');
        let written = writer.file.0.write_all(&bytes).and_then(|()| {
            if sync {
                writer.file.0.sync_data()
            } else {
                Ok(())
            }
        });
        written.map_err(|why| {
            let why = why.to_string();
            writer.broken = Some(why.clone());
            writer.failed = Some(at);
            why
        })
    }

    /// Idempotently append an external line carrying sender `id` (#1406).
    /// Returns `AlreadyRecorded` without writing a duplicate if `id` was seen.
    #[cfg(test)]
    #[track_caller]
    pub fn append_external(&self, id: &str, payload: Value) -> Result<AppendOutcome, String> {
        if id.trim().is_empty() {
            return Err("external append requires a non-empty id".to_owned());
        }
        {
            let writer = self.writer();
            if writer.external_ids.contains(id) {
                return Ok(AppendOutcome::AlreadyRecorded);
            }
        }
        let mut line = encode_external(&External {
            id: id.to_owned(),
            payload,
        });
        if let Value::Object(map) = &mut line {
            map.insert("at".to_owned(), json!(time::format_utc(time::now_secs())));
        }
        self.write(&line, true)?;
        Ok(AppendOutcome::Recorded)
    }

    /// Write that the goal was set or ended.
    #[track_caller]
    pub fn goal(&self, happened: &crate::goal::Happened) -> Result<(), String> {
        self.write(&encode(happened), true)
    }

    /// Write an opening line for a multi-file change, synced before the first write (#1736).
    #[track_caller]
    pub(crate) fn open_change(&self, open: &super::change::OpenChange) -> Result<(), String> {
        self.write(&super::change::encode_open(open), true)
    }

    /// Write a closing line for a multi-file change, synced after the last write (#1736).
    #[track_caller]
    pub(crate) fn close_change(&self, call: writfold_harness::id::CallId) -> Result<(), String> {
        self.write(&super::change::encode_closed(call), true)
    }

    /// Write a program-mail fate host line, synced (#1082).
    #[track_caller]
    pub(crate) fn fate(&self, line: &super::fate::Fate) -> Result<(), String> {
        self.write(&super::fate::encode(line), true)
    }

    /// Write `picture_sent`, synced before the request leaves (#1593).
    #[track_caller]
    pub(crate) fn picture_sent(&self, line: &super::picture::PictureSent) -> Result<(), String> {
        self.write(&super::picture::encode_sent(line), true)
    }

    /// Write `picture_settled` when the request ends (#1593).
    #[track_caller]
    pub(crate) fn picture_settled(
        &self,
        line: &super::picture::PictureSettled,
    ) -> Result<(), String> {
        self.write(&super::picture::encode_settled(line), false)
    }

    /// Write `picture_left`, synced before the next request (#1593).
    #[track_caller]
    pub(crate) fn picture_left(&self, line: &super::picture::PictureLeft) -> Result<(), String> {
        self.write(&super::picture::encode_left(line), true)
    }

    /// Write `text_withheld`, synced before sending the retry (#1598).
    #[track_caller]
    pub(crate) fn text_withheld(&self, line: &super::withhold::TextWithheld) -> Result<(), String> {
        self.write(&super::withhold::encode(line), true)
    }

    /// Another handle on the open file, to prove who holds its lock.
    #[cfg(test)]
    pub(super) fn file(&self) -> std::io::Result<File> {
        self.writer().file.0.try_clone()
    }
}
