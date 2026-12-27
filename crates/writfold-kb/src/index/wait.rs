//! How long a read or a write of the index waits for another process,
//! and the one time that a hook of the guard has for all its waits
//! (#1270) and for its work on the index (#1272).
use super::busy::{BRIEF_WAIT, READ_WAIT};
use rusqlite::Connection;
use std::sync::{Mutex, PoisonError};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

/// A hook of the guard on one thread: what it has left to wait for the
/// index, all its waits together, and when its time for work is over
/// ([`Whole::begin`]; `None`: never).
///
/// Both begin as the hook's time for work. A harness ends a hook at its
/// timeout (10 s as the plugin registers it) and then lets the call
/// through. A hook that waited as a command does, [`READ_WAIT`] at each
/// read, would let through what its rule refuses whenever another
/// process held the index that long (#1270). Up to v0.6.0-dev.90.5 the
/// waits had two seconds of their own. A hook that goes on looking for
/// an index to decide from until its time for work is over (#1272) then
/// did so without waiting: it took the write lock when it was free,
/// derived, and lost the derivation to the first reader its commit met,
/// while it kept the others from the lock. The time slept is what is
/// counted against the waits, so a loaded machine does not stretch them,
/// and no wait goes on past the time for work.
#[derive(Clone, Copy)]
struct Hook {
    left: Duration,
    until: Option<Instant>,
    /// A guard's hook, whose reads come out of `left` too. A verb that
    /// writes ([`Writing`]) is not: its reads wait as a command's do.
    reads: bool,
}

/// The guard's hook each thread runs;
/// a thread that runs none has no entry. A hook is one thread, and a host
/// that runs hooks in its own process runs several at once, so this is
/// kept by thread. It is a list and not a `thread_local!`, whose body the
/// quality check does not read; it has an entry only while a hook runs.
///
/// A hook that panics drops its [`Whole`] as it unwinds, which takes its
/// entry away. A lock that a panic poisoned is used as it is: nothing
/// here can stop half way through a change to the list, so what is left
/// is still counted, and no wait is without a bound.
struct Left(Mutex<Vec<(ThreadId, Hook)>>);

static LEFT: Left = Left(Mutex::new(Vec::new()));

impl Left {
    fn hook(&self) -> Option<Hook> {
        let me = std::thread::current().id();
        let all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.iter().find(|(id, _)| *id == me).map(|(_, hook)| *hook)
    }

    fn get(&self) -> Option<Duration> {
        self.hook().map(|hook| hook.left)
    }

    fn set(&self, hook: Option<Hook>) {
        let me = std::thread::current().id();
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.retain(|(id, _)| *id != me);
        if let Some(hook) = hook {
            all.push((me, hook));
        }
    }
}

/// One hook of the guard on this thread, from [`Whole::begin`] until it is
/// dropped: its waits for the index come out of one time, and its work
/// on the index and its reads of Git end with it.
pub struct Whole(Option<Duration>);

impl Whole {
    /// Begin a hook of the guard that has `work` for its work (`None`:
    /// this is no such hook); inside another one, go on with what that
    /// one has left.
    ///
    /// A harness ends a hook at its timeout and then lets the call
    /// through, so a hook that refreshes a far-behind index or waits for
    /// a Git that does not answer lets through what its rule refuses
    /// (#1272). Past `work` a refresh stores nothing and stops
    /// ([`overdue`]), and a read of Git has what is left ([`work_left`]):
    /// the rule's fact is unread, which takes the rule's action.
    pub fn begin(work: Option<Duration>) -> Self {
        let before = LEFT.get();
        if let (Some(work), None) = (work, before) {
            LEFT.set(Some(Hook {
                left: work,
                until: Instant::now().checked_add(work),
                reads: true,
            }));
        }
        Self(before)
    }
}

/// The one wait of a verb that writes (#1662): from [`Writing::begin`]
/// until it is dropped, the write locks this thread meets come out of one
/// [`BRIEF_WAIT`] together. The verb opens the index before its write and
/// again after it, and behind another process's refresh each opening
/// waited its own.
pub struct Writing(bool);

impl Writing {
    /// Begin; inside a hook or another verb, go on with its time.
    pub fn begin() -> Self {
        let first = LEFT.hook().is_none();
        if first {
            LEFT.set(Some(Hook {
                left: BRIEF_WAIT,
                until: None,
                reads: false,
            }));
        }
        Self(first)
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        if self.0 {
            LEFT.set(None);
        }
    }
}

/// Whether reads on this thread come out of a hook's one time.
fn reads_counted() -> bool {
    LEFT.hook().is_some_and(|hook| hook.reads)
}

/// Whether the hook of the guard on this thread has used its time for
/// work. Never outside such a hook: a command has no such time.
pub fn overdue() -> bool {
    work_left().is_some_and(|left| left.is_zero())
}

/// What the hook of the guard on this thread has left for work; `None`
/// outside one.
pub fn work_left() -> Option<Duration> {
    let until = LEFT.hook()?.until?;
    Some(until.saturating_duration_since(Instant::now()))
}

impl Drop for Whole {
    fn drop(&mut self) {
        if self.0.is_none() {
            LEFT.set(None);
            super::rounds::forget();
        }
    }
}

/// The waits between the first tries for a lock, in milliseconds, as
/// SQLite's own busy handler makes them for a command; every later one
/// is [`LONGEST_NAP`]. A hook that tried every 10 ms won the write lock
/// from the commands and the rebuilds that waited beside it.
const NAPS: [u64; 12] = [1, 2, 5, 10, 15, 20, 25, 25, 25, 50, 50, 100];

/// The wait between two tries for a lock after the first twelve.
const LONGEST_NAP: Duration = Duration::from_millis(100);

/// The wait before try number `tries` (from 0), and all the waits before
/// that one together.
fn naps(tries: i32) -> (Duration, Duration) {
    let tries = usize::try_from(tries).unwrap_or(usize::MAX);
    let nap = NAPS
        .get(tries)
        .map_or(LONGEST_NAP, |ms| Duration::from_millis(*ms));
    let listed: u64 = NAPS.iter().take(tries).sum();
    let later = u32::try_from(tries.saturating_sub(NAPS.len())).unwrap_or(u32::MAX);
    let before = Duration::from_millis(listed).saturating_add(LONGEST_NAP.saturating_mul(later));
    (nap, before)
}

/// Sleep `nap` at most and count it, as long as the hook has wait left
/// and its time for work is not over. The time slept is what is counted,
/// so a loaded machine does not stretch the bound.
fn sleep(nap: Duration) -> bool {
    let Some(left) = LEFT.get().filter(|left| !left.is_zero() && !overdue()) else {
        return false;
    };
    let began = Instant::now();
    std::thread::sleep(left.min(nap));
    spend(began.elapsed());
    true
}

/// SQLite's busy handler in a guard's hook: sleep and try again.
fn nap(tries: i32) -> bool {
    sleep(naps(tries).0)
}

/// [`nap`] for a write: [`BRIEF_WAIT`] at most for one lock, since a
/// writer that waits keeps new readers out.
fn nap_briefly(tries: i32) -> bool {
    let (nap, before) = naps(tries);
    let left = BRIEF_WAIT.saturating_sub(before);
    !left.is_zero() && sleep(nap.min(left))
}

/// Count `waited` against the wait of the guard's hook on this thread.
pub fn spend(waited: Duration) {
    if let Some(hook) = LEFT.hook() {
        LEFT.set(Some(Hook {
            left: hook.left.saturating_sub(waited),
            ..hook
        }));
    }
}

/// How long to wait for a builder: [`BRIEF_WAIT`], or what a guard's hook
/// has left when that is less.
pub fn brief() -> Duration {
    let left = LEFT.get().map_or(BRIEF_WAIT, |left| left.min(BRIEF_WAIT));
    work_left().map_or(left, |work| work.min(left))
}

/// Set how long reads on `conn` wait for another process's write: a
/// command's [`READ_WAIT`]; a hook's [`BRIEF_WAIT`]; in a hook of the
/// guard, what the hook has left ([`Whole`]).
pub fn reads_wait(conn: &Connection, hook: bool) -> rusqlite::Result<()> {
    if reads_counted() {
        conn.busy_handler(Some(nap))
    } else {
        conn.busy_timeout(if hook { BRIEF_WAIT } else { READ_WAIT })
    }
}

/// Set how long a write on `conn` waits: [`BRIEF_WAIT`], and in a hook of
/// the guard no longer than the hook has left.
pub fn write_waits(conn: &Connection) -> rusqlite::Result<()> {
    if LEFT.get().is_some() {
        conn.busy_handler(Some(nap_briefly))
    } else {
        conn.busy_timeout(BRIEF_WAIT)
    }
}

/// The wait reads on `conn` have now, to give to [`reads_wait_again`]
/// after a write.
pub fn reads_waited(conn: &Connection) -> Duration {
    let ms: rusqlite::Result<u64> = conn.query_row("PRAGMA busy_timeout", [], |r| r.get(0));
    ms.map_or(READ_WAIT, Duration::from_millis)
}

/// After a write: reads on `conn` wait `before` again, or in a hook of
/// the guard what the hook has left.
pub fn reads_wait_again(conn: &Connection, before: Duration) -> rusqlite::Result<()> {
    if reads_counted() {
        conn.busy_handler(Some(nap))
    } else {
        conn.busy_timeout(before)
    }
}

#[cfg(test)]
mod tests {
    use super::write_waits;
    use super::{BRIEF_WAIT, Whole, brief, overdue, reads_wait, spend, work_left};
    use crate::index::busy::is_busy;
    use rusqlite::Connection;
    use std::time::{Duration, Instant};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// A hook of the guard with time for work that no test uses up.
    const HOUR: Duration = Duration::from_secs(3600);
    const LONG: Option<Duration> = Some(HOUR);
    /// A hook's time that a test waits out.
    const SHORT: Duration = Duration::from_millis(1200);

    /// A command has no time that ends; a hook of the guard has, a hook
    /// inside it shares it, and the next hook on the thread begins anew.
    #[test]
    fn the_work_of_a_guard_hook_ends_with_its_time() {
        assert!(!overdue());
        assert_eq!(work_left(), None);
        let none = Whole::begin(None);
        assert!(!overdue());
        drop(none);
        let outer = Whole::begin(Some(Duration::ZERO));
        assert!(overdue());
        let inner = Whole::begin(LONG);
        assert!(overdue(), "a hook inside another one has that one's time");
        drop(inner);
        assert!(overdue());
        drop(outer);
        assert!(!overdue());
        let _next = Whole::begin(LONG);
        assert!(!overdue());
        assert!(work_left().is_some_and(|left| left > Duration::from_secs(3000)));
        // Its waits have all of that time, and no two seconds of their
        // own.
        assert_eq!(super::LEFT.get(), LONG);
    }

    fn count(conn: &Connection) -> rusqlite::Result<i64> {
        conn.query_row("SELECT count(*) FROM meta", [], |r| r.get(0))
    }

    fn set(conn: &Connection) -> rusqlite::Result<u64> {
        conn.query_row("PRAGMA busy_timeout", [], |r| r.get(0))
    }

    /// Another process keeps the index for the whole hook: the first read
    /// waits, and what comes after it, on any connection, does not.
    #[test]
    fn the_waits_of_one_guard_hook_come_out_of_one_wait() -> TestResult {
        let dir = writfold_runtime::testdir::Dir::new("wait")?;
        let file = dir.path().join("index.sqlite");
        let holder = Connection::open(&file)?;
        holder.execute_batch("CREATE TABLE meta(key, value); BEGIN EXCLUSIVE")?;
        let whole = Whole::begin(Some(SHORT));
        assert_eq!(brief(), BRIEF_WAIT);
        let (first, second) = (Connection::open(&file)?, Connection::open(&file)?);
        reads_wait(&first, true)?;
        let began = Instant::now();
        assert!(count(&first).err().is_some_and(|e| is_busy(&e)));
        let waited = began.elapsed();
        // The hook's time, and not the ten seconds of a command.
        assert!(waited >= SHORT - Duration::from_millis(200), "{waited:?}");
        assert!(waited < SHORT * 3, "{waited:?}");
        // The same connection again, another one, a write, a builder.
        let began = Instant::now();
        assert!(count(&first).err().is_some_and(|e| is_busy(&e)));
        reads_wait(&second, true)?;
        assert!(count(&second).err().is_some_and(|e| is_busy(&e)));
        write_waits(&second)?;
        let write = second.execute_batch("BEGIN IMMEDIATE").err();
        assert!(write.is_some_and(|e| is_busy(&e)));
        assert_eq!(brief(), Duration::ZERO);
        assert!(began.elapsed() < Duration::from_millis(500), "waited again");
        // The next hook on this thread has its own wait.
        drop(whole);
        let _next = Whole::begin(LONG);
        assert_eq!(brief(), BRIEF_WAIT);
        Ok(())
    }

    /// A write that meets a lock waits half a second, also in a hook of
    /// the guard that has more left; the rest is there for the reads.
    #[test]
    fn a_write_in_a_guard_hook_waits_briefly() -> TestResult {
        let dir = writfold_runtime::testdir::Dir::new("wait")?;
        let file = dir.path().join("index.sqlite");
        let holder = Connection::open(&file)?;
        holder.execute_batch("CREATE TABLE meta(key, value); BEGIN EXCLUSIVE")?;
        let _whole = Whole::begin(LONG);
        let conn = Connection::open(&file)?;
        write_waits(&conn)?;
        let began = Instant::now();
        let write = conn.execute_batch("BEGIN IMMEDIATE").err();
        assert!(write.is_some_and(|e| is_busy(&e)));
        let waited = began.elapsed();
        assert!(waited >= BRIEF_WAIT, "{waited:?}");
        assert!(waited < BRIEF_WAIT * 4, "{waited:?}");
        assert_eq!(brief(), BRIEF_WAIT, "less than half a second is left");
        Ok(())
    }

    /// A hook tries for a lock as often as a command does: SQLite's own
    /// waits, and 100 ms from the thirteenth try on.
    #[test]
    fn a_hook_waits_between_tries_as_a_command_does() {
        let ms = Duration::from_millis;
        assert_eq!(super::naps(0), (ms(1), ms(0)));
        assert_eq!(super::naps(3), (ms(10), ms(8)));
        assert_eq!(super::naps(11), (ms(100), ms(228)));
        assert_eq!(super::naps(12), (ms(100), ms(328)));
        assert_eq!(super::naps(15), (ms(100), ms(628)));
    }

    /// A hook that ends by a panic leaves no entry behind, and a lock
    /// that a panic poisoned still counts what a hook has left.
    #[test]
    fn a_panic_leaves_no_entry_and_a_poisoned_lock_still_bounds() -> TestResult {
        let entry = |id| {
            let all = super::LEFT.0.lock().unwrap_or_else(|e| e.into_inner());
            all.iter().any(|(thread, _)| *thread == id)
        };
        let hook = std::thread::spawn(|| {
            let _whole = Whole::begin(LONG);
            assert!(brief() > Duration::ZERO);
            std::panic::resume_unwind(Box::new(std::thread::current().id()));
        });
        let ended = hook.join().err().ok_or("the hook did not panic")?;
        let id = ended
            .downcast::<std::thread::ThreadId>()
            .unwrap_or_else(|other| std::panic::resume_unwind(other));
        assert!(!entry(*id), "the entry of a hook that panicked");
        let poison = std::thread::spawn(|| {
            let _held = super::LEFT.0.lock();
            std::panic::resume_unwind(Box::new(()));
        });
        assert!(poison.join().is_err());
        assert!(super::LEFT.0.is_poisoned());
        let _whole = Whole::begin(LONG);
        assert_eq!(brief(), BRIEF_WAIT);
        spend(HOUR);
        assert_eq!(
            brief(),
            Duration::ZERO,
            "nothing is left, and that is known"
        );
        assert!(!super::nap(0), "a wait without a bound");
        Ok(())
    }

    /// Outside a hook of the guard a read waits as a command's or as a
    /// hook's, and a hook inside a hook goes on with what is left.
    #[test]
    fn a_command_and_a_hook_wait_as_before_and_a_nested_hook_shares() -> TestResult {
        let conn = Connection::open_in_memory()?;
        reads_wait(&conn, false)?;
        assert_eq!(set(&conn)?, 10_000);
        reads_wait(&conn, true)?;
        assert_eq!(set(&conn)?, 500);
        write_waits(&conn)?;
        assert_eq!(set(&conn)?, 500);
        // No hook: nothing is counted.
        let none = Whole::begin(None);
        spend(HOUR);
        assert_eq!(brief(), BRIEF_WAIT);
        drop(none);
        let outer = Whole::begin(LONG);
        spend(HOUR - Duration::from_millis(300));
        let inner = Whole::begin(LONG);
        assert_eq!(brief(), Duration::from_millis(300));
        spend(Duration::from_millis(200));
        drop(inner);
        assert_eq!(
            brief(),
            Duration::from_millis(100),
            "the inner one's waits count"
        );
        drop(outer);
        assert_eq!(brief(), BRIEF_WAIT);
        Ok(())
    }
}
