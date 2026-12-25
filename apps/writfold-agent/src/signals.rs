//! One orderly end for `SIGTERM`, `SIGINT` and `SIGHUP` (#1545). A sitting
//! says what a signal has to stop; the watch runs that once, on a thread of
//! its own, and the sitting's loop then ends as it does at a hangup: what
//! runs is stopped, Core closes the attempts of the gates that ran, the
//! journal gets its last lines and the terminal is given back. The exit
//! code tells the signal as a shell expects it: 128 and its number.
//!
//! The orderly end has an end of its own. After [`LIMIT`], or when a second
//! `SIGTERM` or `SIGINT` comes, the process leaves at once with the same
//! code. What comes within [`SAME`] of the first is the same telling:
//! `timeout` and a shell signal a process and then its group. A second
//! `SIGHUP` is never counted: a closing terminal tells its hangup twice,
//! once for the terminal and once for the shell that ends.
//!
//! Until a sitting asks, no signal is taken: a process with nothing to end
//! in order dies at once, as before.
use crate::tools::run::stops::Stops;
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, Once, PoisonError};
use std::time::{Duration, Instant};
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

/// The signal that ends the process, if one came.
pub fn came() -> Option<i32> {
    Some(CAME.load(Ordering::SeqCst)).filter(|signal| *signal != 0)
}

/// What the process exits with: the signal's code when one came.
pub fn code(code: u8) -> u8 {
    came().map_or(code, of)
}

fn of(signal: i32) -> u8 {
    u8::try_from(signal.saturating_add(128)).unwrap_or(u8::MAX)
}

/// Run `stop` when a signal comes: it must only tell (set a flag, wake a
/// thread) and may run twice. The first call starts the watch. Without a
/// watch (no handler could be set) a signal ends the process as before.
pub fn at_signal(stop: impl Fn() + Send + 'static) {
    let late = came().is_some();
    if late {
        stop();
    }
    (STOPS.lock().unwrap_or_else(PoisonError::into_inner)).push(Box::new(stop));
    WATCH.call_once(|| {
        if let Ok(signals) = Signals::new([SIGTERM, SIGINT, SIGHUP]) {
            std::thread::spawn(move || watch(signals));
        }
    });
}

fn watch(mut signals: Signals) {
    let Some(first) = signals.forever().next() else {
        return;
    };
    CAME.store(first, Ordering::SeqCst);
    for stop in STOPS.lock().unwrap_or_else(PoisonError::into_inner).iter() {
        stop();
    }
    let began = Instant::now();
    loop {
        std::thread::sleep(BEAT);
        // Every one is taken, so that none waits to be counted later.
        let others = signals.pending().filter(|signal| *signal != SIGHUP).count();
        let again = others > 0 && began.elapsed() >= SAME;
        if again || began.elapsed() >= LIMIT {
            crate::terminal::give_back();
            std::process::exit(i32::from(of(first)));
        }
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
    #[test]
    fn the_code_tells_the_signal_as_a_shell_expects_it() {
        assert_eq!(super::of(super::SIGTERM), 143);
        assert_eq!(super::of(super::SIGINT), 130);
        assert_eq!(super::of(super::SIGHUP), 129);
        // No signal came in this process: the code stays.
        assert_eq!(super::code(7), 7);
    }
}
