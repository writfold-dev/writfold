//! When a try for a view over a sibling's index may be made again (#1357).
//!
//! A try that outlasts its time leaves a note beside this work tree's
//! index: the sibling's file, how many tries of it failed in a row, and
//! when the last one did. The next try waits [`FIRST`], twice as long
//! after each further failure and [`LONGEST`] at most. Another file of
//! the sibling is tried at once. A try that succeeds removes the note, as
//! does an index put in place here ([`super::super::place`]).
//!
//! The clock decides only whether the work is tried, never what a try
//! answers. A note from more than [`LONGEST`] ahead of the clock counts
//! as old, so a clock set back holds no try up for long.
use super::super::place::SLOW_VIEW;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The wait after one failed try.
const FIRST: Duration = Duration::from_secs(5);

/// The longest wait.
const LONGEST: Duration = Duration::from_secs(60);

/// What the note says of one file of a sibling.
struct Note {
    failed: u32,
    /// Since the Unix epoch.
    at: Duration,
}

impl Note {
    fn read(dir: &Path, name: &str) -> Option<Self> {
        let text = std::fs::read_to_string(dir.join(SLOW_VIEW)).ok()?;
        let mut lines = text.lines();
        if lines.next()? != name {
            return None;
        }
        Some(Self {
            failed: lines.next()?.parse().ok()?,
            at: Duration::from_millis(lines.next()?.parse().ok()?),
        })
    }

    fn holds(&self, now: Duration) -> bool {
        let doubled = 2_u32.saturating_pow(self.failed.saturating_sub(1));
        let wait = FIRST.saturating_mul(doubled).min(LONGEST);
        self.at <= now.saturating_add(LONGEST) && now < self.at.saturating_add(wait)
    }
}

fn since_epoch(now: SystemTime) -> Duration {
    now.duration_since(UNIX_EPOCH).unwrap_or_default()
}

/// Whether a try of the sibling's file `name` has to wait at `now`.
pub(super) fn waits(dir: &Path, name: &str, now: SystemTime) -> bool {
    Note::read(dir, name).is_some_and(|note| note.holds(since_epoch(now)))
}

/// Note that a try of `name` failed at `now`. Processes that try at once
/// and fail count as one: a note that already holds is left as it is. A
/// note that cannot be written costs the next hook one more try.
pub(super) fn failed(dir: &Path, name: &str, now: SystemTime) {
    let now = since_epoch(now);
    let before = Note::read(dir, name);
    if before.as_ref().is_some_and(|note| note.holds(now)) {
        return;
    }
    let failed = before.map_or(0, |note| note.failed).saturating_add(1);
    let text = format!("{name}\n{failed}\n{}\n", now.as_millis());
    let temporary = dir.join(format!("{SLOW_VIEW}.{}", std::process::id()));
    let written = std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(&temporary, text))
        .and_then(|()| std::fs::rename(&temporary, dir.join(SLOW_VIEW)));
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
}

/// A try succeeded: there is nothing to wait for.
pub(super) fn succeeded(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(SLOW_VIEW));
}

#[cfg(test)]
mod tests {
    use super::{failed, succeeded, waits};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_000_000 + seconds)
    }

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// Two tries that fail: the second may be made five seconds after the
    /// first, and the third ten seconds after the second.
    #[test]
    fn each_failed_try_doubles_the_wait() -> TestResult {
        let held = writfold_runtime::testdir::Dir::new("backoff")?;
        let dir = held.path();
        assert!(!waits(dir, "a", at(0)));
        failed(dir, "a", at(0));
        assert!(waits(dir, "a", at(4)));
        assert!(!waits(dir, "a", at(5)));
        assert!(!waits(dir, "another file", at(1)));
        failed(dir, "a", at(5));
        assert!(waits(dir, "a", at(14)));
        assert!(!waits(dir, "a", at(15)));
        succeeded(dir);
        assert!(!waits(dir, "a", at(6)));
        Ok(())
    }

    #[test]
    fn the_wait_ends_at_a_minute_and_tries_at_once_count_as_one() -> TestResult {
        let held = writfold_runtime::testdir::Dir::new("backoff")?;
        let dir = held.path();
        // Twenty processes that fail together: one failure.
        for late in 0..20 {
            failed(dir, "a", at(late / 10));
        }
        assert!(!waits(dir, "a", at(5)));
        let mut now = 0;
        for _ in 0..10 {
            now += 100;
            failed(dir, "a", at(now));
        }
        assert!(waits(dir, "a", at(now + 59)));
        assert!(!waits(dir, "a", at(now + 60)));
        // A clock set back: a little waits, far back counts as old.
        assert!(waits(dir, "a", at(now - 30)));
        assert!(!waits(dir, "a", at(now - 61)));
        Ok(())
    }
}
