//! One builder at a time (#1226): an advisory lock on a file beside the
//! index, `kb-index-<root>.build.lock`.
//!
//! Whoever builds an index (a rebuild, a verify's shadow) holds it from
//! before its first temporary until its file is in place. The others wait
//! for it within a bound and then look again: when an index is there by
//! then, they use it and do not build the same thing beside it. Only a
//! holder sweeps, so a sweep never takes a file somebody is building,
//! whatever process ids look like from where it runs. The kernel drops
//! the lock when its holder dies; the holder's line in the file is read
//! only while somebody holds the lock.
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The lock, held until dropped.
pub struct Held {
    file: File,
    /// The kernel granted the lock. `false` on a file system without
    /// locks: this process goes on, as before, and sweeps nothing.
    pub sure: bool,
    /// Another process held it first, so what was observed before the
    /// wait may be old.
    pub waited: bool,
}

pub enum Wait {
    Held(Held),
    /// The wait is over without the lock: what the caller waited for is
    /// there (the holder put an index in place).
    Ready,
    /// Not free within the bound: who holds it, as `pid N (WHAT, S s)`.
    Busy(String),
    /// The lock file cannot be written here (a read-only directory): this
    /// process may read an index and build none.
    ReadOnly,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Who holds the lock, from the line the holder wrote.
fn holder(file: &mut File) -> String {
    let mut text = String::new();
    let read = file
        .seek(SeekFrom::Start(0))
        .and_then(|_| file.read_to_string(&mut text));
    let mut fields = text.split_whitespace();
    match (read, fields.next(), fields.next(), fields.next()) {
        (Ok(_), Some(pid), Some(what), Some(since)) => {
            let age = since.parse::<u64>().map_or(0, |s| now().saturating_sub(s));
            format!("pid {pid} ({what}, {age} s)")
        }
        _ => "another process".to_owned(),
    }
}

/// Take the lock at `path` for `what` (`build`, `rebuild`, `verify`),
/// waiting up to `wait` for another holder. `ready` is asked while it
/// waits: a caller that only needs what the holder is making stops
/// waiting when that is there, and does not queue behind the next holder.
pub fn acquire(
    path: &Path,
    what: &str,
    wait: Duration,
    ready: &dyn Fn() -> bool,
) -> std::io::Result<Wait> {
    let opened = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path);
    let mut file = match opened {
        Ok(file) => file,
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
            ) =>
        {
            return Ok(Wait::ReadOnly);
        }
        Err(error) => return Err(error),
    };
    let deadline = Instant::now() + wait;
    let mut pause = Duration::from_millis(2);
    let mut waited = false;
    let sure = loop {
        match file.try_lock() {
            Ok(()) => break true,
            Err(TryLockError::WouldBlock) if ready() => return Ok(Wait::Ready),
            Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                waited = true;
                std::thread::sleep(pause);
                pause = (pause * 2).min(Duration::from_millis(50));
            }
            Err(TryLockError::WouldBlock) => return Ok(Wait::Busy(holder(&mut file))),
            // A file system without locks: go on unlocked, as before.
            Err(TryLockError::Error(_)) => break false,
        }
    };
    if sure {
        let line = format!("{} {what} {}\n", std::process::id(), now());
        #[expect(
            clippy::let_underscore_must_use,
            reason = "the holder's line is for the waiters' message only"
        )]
        let _ = file
            .set_len(0)
            .and_then(|()| file.seek(SeekFrom::Start(0)))
            .and_then(|_| file.write_all(line.as_bytes()));
    }
    Ok(Wait::Held(Held { file, sure, waited }))
}

/// What a process that takes no lock saw of it.
pub enum Watched {
    /// Nobody holds it (or there is no lock file, or no locks here).
    Free,
    /// What the caller waited for is there.
    Ready,
    /// Held past the bound: who holds it, as `pid N (WHAT, S s)`.
    Held(String),
}

/// Look at the lock at `path` for up to `wait` without taking it or
/// making its file: for a hook, which builds nothing and only says what
/// it saw. The shared lock it tries is given back at once.
pub fn watch(path: &Path, wait: Duration, ready: &dyn Fn() -> bool) -> Watched {
    let Ok(mut file) = crate::files::open(path) else {
        return Watched::Free;
    };
    let deadline = Instant::now() + wait;
    let mut pause = Duration::from_millis(2);
    loop {
        if ready() {
            return Watched::Ready;
        }
        match file.try_lock_shared() {
            Ok(()) => {
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "closing the file gives the lock back as well"
                )]
                let _ = file.unlock();
                return Watched::Free;
            }
            Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(pause);
                pause = (pause * 2).min(Duration::from_millis(50));
            }
            Err(TryLockError::WouldBlock) => return Watched::Held(holder(&mut file)),
            Err(TryLockError::Error(_)) => return Watched::Free,
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "Drop cannot fail; close releases the lock"
        )]
        let _ = self.file.unlock();
    }
}
