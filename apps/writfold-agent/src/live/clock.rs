//! What the live worker gives the driver of its own: the engine's time and
//! what wakes its wait.
use std::sync::Arc;
use std::time::{Duration, Instant};
use writfold_harness::{drive::Driver, engine::Engine};

/// What wakes the worker's wait for the driver.
pub(super) type Wake = Arc<dyn Fn() + Send + Sync>;

/// The engine's time: it goes on from the last time of the journal, so that
/// a wait asked for after a resume is as long as it says (#1828).
#[derive(Clone, Copy)]
pub(super) struct Clock {
    began: Instant,
    from_ms: u64,
}

impl Clock {
    pub(super) fn from(from_ms: u64) -> Self {
        Clock {
            began: Instant::now(),
            from_ms,
        }
    }

    pub(super) fn now(&self) -> u64 {
        let ran = u64::try_from(self.began.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.from_ms.saturating_add(ran)
    }

    /// How long until `at`; none when nothing is due.
    pub(super) fn until(&self, at: Option<u64>) -> Option<Duration> {
        at.map(|at| Duration::from_millis(at.saturating_sub(self.now())))
    }

    /// Give the driver the time as it is.
    pub(super) fn beat(&self, driver: &mut Driver, engine: &Engine) {
        driver.beat(self.now(), engine);
    }
}
