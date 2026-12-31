//! One orderly end for `SIGTERM`, `SIGINT` and `SIGHUP` (#1545). A sitting
//! says what a signal has to stop; the watch runs that once, on a thread of
//! its own, and the sitting's loop then ends as it does at a hangup: what
//! runs is stopped, Core closes the attempts of the gates that ran, the
//! journal gets its last lines and the terminal is given back. Then the
//! process dies of the signal, as it would have with no watch: a shell
//! shows 128 and its number, bash stops a loop at ctrl+c, and a supervisor
//! sees the stop it asked for.
//!
//! The orderly end has an end of its own. After [`LIMIT`], or when a second
//! `SIGTERM` or `SIGINT` comes, the process dies at once. What comes within
//! [`SAME`] of the first is the same telling: `timeout` and a shell signal
//! a process and then its group. A second `SIGHUP` is never counted: a
//! closing terminal tells its hangup twice, once for the terminal and once
//! for the shell that ends.
//!
//! A signal that was ignored when the process began stays ignored: under
//! `nohup` no hangup is taken, and in a job a script started with `&` no
//! interrupt. Until a sitting asks, no signal is taken at all: a process
//! with nothing to end in order dies at once, as before.
use crate::tools::run::stops::Stops;
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex, Once, PoisonError};
#[cfg(not(loom))]
use std::task::Poll;
use std::time::{Duration, Instant};
#[cfg(not(loom))]
use tokio::signal::unix::{Signal, SignalKind, signal as unix_signal};
use writfold_harness::{drive::Driver, event::Event, id::AgentId};

/// How long the orderly end may take.
const LIMIT: Duration = Duration::from_secs(5);
/// Within this long of the first signal, another is the same telling.
const SAME: Duration = Duration::from_millis(500);
/// How often the watch looks for a second signal while the end is on.
const BEAT: Duration = Duration::from_millis(20);

/// The first signal that came; 0 for none.
static CAME: AtomicI32 = AtomicI32::new(0);
static STOPS: Mutex<Vec<Box<dyn Fn() + Send>>> = Mutex::new(Vec::new());
static WATCH: Once = Once::new();
/// The terminal is another program's for now (the operator's editor).
static LENT: AtomicBool = AtomicBool::new(false);

/// The signal that ends the process, if one came.
pub fn came() -> Option<i32> {
    Some(CAME.load(Ordering::SeqCst)).filter(|signal| *signal != 0)
}

/// After the orderly end: die of the signal that came. Returns when none
/// did, or when dying of it failed, and the caller exits as it would.
pub fn die() {
    let Some(signal) = came() else {
        return;
    };
    // Dying runs no clean-up: what was written is sent first.
    io::stdout().flush().unwrap_or_default();
    io::stderr().flush().unwrap_or_default();
    signal_hook::low_level::emulate_default_handler(signal).unwrap_or_default();
}

/// Start the watch with nothing to stop yet: for a sitting that takes the
/// terminal before its loop can be told to leave.
pub fn watch() {
    at_signal(|| {});
}

/// Run `stop` when a signal comes: it must only tell (set a flag, wake a
/// thread) and may run twice. The first call starts the watch. Without a
/// watch (no handler could be set, or all three were ignored when the
/// process began) a signal does what it did before.
pub fn at_signal(stop: impl Fn() + Send + 'static) {
    {
        let mut stops = STOPS.lock().unwrap_or_else(PoisonError::into_inner);
        stops.push(Box::new(stop));
        // Asked under the lock: the watch runs what is here once it holds
        // the lock, and a signal it has already taken is run for here.
        if came().is_some()
            && let Some(stop) = stops.last()
        {
            stop();
        }
    }
    WATCH.call_once(|| {
        #[cfg(not(loom))]
        {
            let ignored =
                ignored_in(&std::fs::read_to_string("/proc/self/status").unwrap_or_default());
            let taken: Vec<i32> = [SIGTERM, SIGINT, SIGHUP]
                .into_iter()
                .filter(|sig| !ignored.contains(sig))
                .collect();
            if taken.is_empty() {
                return;
            }
            let Some(handle) = crate::runtime::handle() else {
                return;
            };
            // Register OS handlers synchronously on the runtime context before
            // returning so a signal arriving immediately is never missed (#1545).
            let _entered = handle.enter();
            let mut streams = Vec::with_capacity(taken.len());
            for sig in taken {
                if let Ok(stream) = unix_signal(SignalKind::from_raw(sig)) {
                    streams.push((sig, stream));
                }
            }
            if !streams.is_empty() {
                crate::runtime::spawn(watching(streams));
            }
        }
    });
}

/// The signals a process ignores, from the `SigIgn` mask of its status
/// file: bit `n - 1` for signal `n`. Where there is no such file (not
/// Linux) none is known to be ignored, and all three are taken.
fn ignored_in(status: &str) -> Vec<i32> {
    let mask = (status.lines())
        .find_map(|line| line.strip_prefix("SigIgn:"))
        .and_then(|mask| u64::from_str_radix(mask.trim(), 16).ok())
        .unwrap_or(0);
    (1..=64)
        .filter(|signal: &i32| mask >> (signal - 1) & 1 == 1)
        .collect()
}

/// While this lives the terminal is another program's: an interrupt typed
/// there is that program's and not the session's, and a forced end writes
/// nothing into its screen.
pub struct Lent;

/// Lend the terminal to another program.
pub fn lend() -> Lent {
    LENT.store(true, Ordering::SeqCst);
    Lent
}

impl Drop for Lent {
    fn drop(&mut self) {
        LENT.store(false, Ordering::SeqCst);
    }
}

/// Whether `signal` is one to act on now.
fn counts(signal: i32) -> bool {
    signal != SIGINT || !LENT.load(Ordering::SeqCst)
}

#[cfg(not(loom))]
async fn next_signal(streams: &mut [(i32, Signal)]) -> Option<i32> {
    std::future::poll_fn(|cx| {
        for (sig, stream) in streams.iter_mut() {
            if let Poll::Ready(Some(())) = stream.poll_recv(cx) {
                return Poll::Ready(Some(*sig));
            }
        }
        Poll::Pending
    })
    .await
}

#[cfg(not(loom))]
async fn watching(mut streams: Vec<(i32, Signal)>) {
    let first = loop {
        match next_signal(&mut streams).await {
            Some(sig) if counts(sig) => break sig,
            Some(_) => {}
            None => return,
        }
    };
    CAME.store(first, Ordering::SeqCst);
    mute_dead_output();
    for stop in STOPS.lock().unwrap_or_else(PoisonError::into_inner).iter() {
        stop();
    }
    let began = tokio::time::Instant::now();
    let deadline = began + LIMIT;
    loop {
        match tokio::time::timeout_at(deadline, next_signal(&mut streams)).await {
            Err(_) => force_die(first),
            Ok(None) => return,
            Ok(Some(sig)) => {
                if sig != SIGHUP && counts(sig) && began.elapsed() >= SAME {
                    force_die(first);
                }
            }
        }
    }
}

#[cfg(not(loom))]
fn force_die(first: i32) -> ! {
    if !LENT.load(Ordering::SeqCst) {
        crate::terminal::give_back();
    }
    signal_hook::low_level::emulate_default_handler(first).unwrap_or_default();
    // Dying of it failed: the code a shell would show.
    std::process::exit(first.saturating_add(128));
}

/// A terminal that closed, or a pipe nobody reads, takes no more output:
/// the null device takes its place, so that what is still written does not
/// fail the end, and a last word on standard error does not panic.
fn mute_dead_output() {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let dead = |fd: rustix::fd::BorrowedFd<'_>| {
        let mut fds = [PollFd::new(&fd, PollFlags::empty())];
        let gone = PollFlags::HUP | PollFlags::ERR;
        poll(&mut fds, Some(&Timespec::default())).is_ok()
            && fds.iter().any(|fd| fd.revents().intersects(gone))
    };
    let Ok(null) = std::fs::OpenOptions::new().write(true).open("/dev/null") else {
        return;
    };
    if dead(rustix::stdio::stdout()) {
        rustix::stdio::dup2_stdout(&null).unwrap_or_default();
    }
    if dead(rustix::stdio::stderr()) {
        rustix::stdio::dup2_stderr(&null).unwrap_or_default();
    }
}

/// The output of a sitting with no terminal: once a signal came, an error
/// in writing is not the session's, and does not end its loop before the
/// journal's last lines.
pub struct Out<W>(pub W);

/// Whether a signal came, asked for a while: a terminal that closes fails
/// a write a moment before its hangup is taken.
fn at_a_signal() -> bool {
    let began = Instant::now();
    while came().is_none() && began.elapsed() < Duration::from_millis(200) {
        std::thread::sleep(BEAT);
    }
    came().is_some()
}

/// What a write is taken for: one that failed at a signal counts as `done`.
fn kept<T>(wrote: io::Result<T>, signalled: impl Fn() -> bool, done: T) -> io::Result<T> {
    match wrote {
        Err(_) if signalled() => Ok(done),
        wrote => wrote,
    }
}

impl<W: Write> Write for Out<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        kept(self.0.write(bytes), at_a_signal, bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        kept(self.0.flush(), at_a_signal, ())
    }
}

/// A sitting with no terminal: a signal stops its commands, and the loop
/// ends the turn as interrupted.
pub struct Sitting {
    told: bool,
}

impl Sitting {
    pub fn over(stops: &Arc<Stops>) -> Self {
        // Weak: the watch outlives the sitting.
        let stops = Arc::downgrade(stops);
        at_signal(move || {
            if let Some(stops) = stops.upgrade() {
                stops.end();
            }
        });
        Sitting { told: false }
    }

    /// Once a signal came: the interrupt, once. One call a step of the loop.
    pub fn heed(&mut self, driver: &mut Driver) {
        if came().is_some() && !std::mem::replace(&mut self.told, true) {
            driver.push(Event::Interrupt {
                agent: AgentId::MAIN,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_signals_ignored_at_the_start_are_read_from_the_status_mask() {
        // What `nohup` leaves: the hangup, beside the pipe Rust ignores.
        let nohup = "Name:\tx\nSigBlk:\t0000000000000000\nSigIgn:\t0000000000001001\nSigCgt:\t0\n";
        assert_eq!(ignored_in(nohup), [SIGHUP, 13]);
        // A job a script started with `&`: the interrupt and the quit.
        assert_eq!(ignored_in("SigIgn:\t0000000000001006\n"), [SIGINT, 3, 13]);
        assert_eq!(ignored_in("SigIgn:\t0000000000004000\n"), [SIGTERM]);
        // No such file, or no such line: none is known to be ignored.
        assert!(ignored_in("").is_empty());
    }

    #[test]
    fn an_interrupt_is_not_the_sessions_while_the_terminal_is_lent() {
        assert!(counts(SIGINT));
        let lent = lend();
        assert!(!counts(SIGINT) && counts(SIGTERM) && counts(SIGHUP));
        drop(lent);
        assert!(counts(SIGINT));
        // No signal came in this process: nothing to die of.
        die();
        assert_eq!(came(), None);
    }

    #[test]
    fn a_write_that_fails_at_a_signal_does_not_fail_the_session() {
        let failed = || Err::<usize, _>(io::Error::other("the terminal closed"));
        assert_eq!(kept(failed(), || true, 7).ok(), Some(7));
        // With no signal the error is the session's, and a write that
        // went through is as it was.
        assert!(kept(failed(), || false, 7).is_err());
        assert_eq!(kept(Ok(3), || true, 7).ok(), Some(3));
    }
}
