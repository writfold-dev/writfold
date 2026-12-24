//! The demo's pace: the canned stream's beats, and the hold where the
//! reviewer is at work and the operator may mail or stop it.
use std::time::{Duration, Instant};

/// The canned stream's pace.
pub(super) struct Pace {
    pub(super) started: Instant,
    pub(super) next_beat: Duration,
    /// When (on the wall clock) the session began waiting here, with the
    /// reviewer at work, for the operator to mail or stop it: the one place
    /// the demo lets a key reach an agent that is still running.
    pub(super) hold: Option<Duration>,
    /// Wall time spent holding: the engine's clock does not run during it,
    /// so no deadline passes while the operator reads.
    pub(super) skipped: Duration,
    /// The session held once already.
    pub(super) spent: bool,
    /// The children whose call has ended.
    pub(super) ended: u8,
    /// The story's time, which the screen shows.
    pub(super) told_ms: u64,
}

impl Pace {
    pub(super) fn new() -> Pace {
        Pace {
            started: Instant::now(),
            next_beat: Duration::ZERO,
            hold: None,
            skipped: Duration::ZERO,
            spent: false,
            ended: 0,
            told_ms: 0,
        }
    }

    /// The engine's time: the wall clock without the time held.
    pub(super) fn now(&self) -> Duration {
        self.started.elapsed().saturating_sub(self.skipped)
    }

    /// Whether the engine waits for the operator now; past the limit the
    /// hold is over for good.
    pub(super) fn holding(&mut self) -> bool {
        match self.hold {
            Some(began) if self.started.elapsed() < began.saturating_add(HOLD) => true,
            Some(_) => {
                self.release();
                false
            }
            None => false,
        }
    }

    /// How much of the hold is left, while holding.
    pub(super) fn hold_left(&self) -> Option<Duration> {
        let began = self.hold?;
        Some(
            began
                .saturating_add(HOLD)
                .saturating_sub(self.started.elapsed()),
        )
    }

    /// The operator acted: the engine's clock goes on from where it was.
    pub(super) fn release(&mut self) {
        if let Some(began) = self.hold.take() {
            let held = self.started.elapsed().saturating_sub(began);
            self.skipped = self.skipped.saturating_add(held);
        }
    }
}

/// How often a quiet demo looks again while a box waits to be armed.
pub(super) const ARM: Duration = Duration::from_millis(100);

/// How long the demo waits for the operator while the reviewer is at work.
pub(super) const HOLD: Duration = Duration::from_secs(25);
