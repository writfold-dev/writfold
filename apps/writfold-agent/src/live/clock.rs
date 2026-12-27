//! What the live worker gives the driver of its own: the engine's time and
//! what wakes its wait.
use std::sync::Arc;
use std::time::Instant;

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
}
