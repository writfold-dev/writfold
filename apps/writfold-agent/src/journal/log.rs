//! The open journal as it is appended to: one file, locked, and what broke
//! it, shared by every writer of the session, so a write that fails leaves
//! the journal refused for all of them.
use super::goal::encode;
use std::fs::File;
use std::io::Write as _;
use std::panic::Location;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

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
    broken: Option<String>,
    /// Where the write that broke it was asked for, until it is taken.
    failed: Option<&'static Location<'static>>,
}

/// What appends to the session's journal.
#[derive(Clone, Debug)]
pub struct Log(Arc<Mutex<Writer>>);

impl Log {
    pub(super) fn over(file: File) -> Self {
        Log(Arc::new(Mutex::new(Writer {
            file: Locked(file),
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

    /// Append one line, on the disk before this returns when `sync`.
    #[track_caller]
    pub(super) fn write(&self, line: &serde_json::Value, sync: bool) -> Result<(), String> {
        let at = Location::caller();
        let mut writer = self.writer();
        if let Some(why) = &writer.broken {
            return Err(format!("an earlier write failed: {why}"));
        }
        let mut bytes = line.to_string().into_bytes();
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

    /// Another handle on the open file, to prove who holds its lock.
    #[cfg(test)]
    pub(super) fn file(&self) -> std::io::Result<File> {
        self.writer().file.0.try_clone()
    }
}
