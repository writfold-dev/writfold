//! When to paint. Input is painted at once; streams share a frame.
//!
//! The clock never sleeps or reads time: the edge tells it `now` and asks.
//! With nothing dirty it asks for no wake at all, so an idle session costs
//! no CPU.

/// The least time between two frames caused by streams. 17 ms keeps a
/// flood under 60 frames a second (16 ms would allow 62.5).
pub const FRAME_INTERVAL_MS: u64 = 17;

/// Why the scene changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cause {
    /// A key, a paste, a resize: the operator is waiting for it.
    Input,
    /// Model text, tool output, a status change.
    Stream,
}

/// Frame pacing.
#[derive(Clone, Copy, Debug)]
pub struct FrameClock {
    interval_ms: u64,
    last_ms: Option<u64>,
    dirty: bool,
    urgent: bool,
}

impl FrameClock {
    pub fn new(interval_ms: u64) -> Self {
        FrameClock {
            interval_ms,
            last_ms: None,
            dirty: false,
            urgent: false,
        }
    }

    /// Something changed.
    pub fn mark(&mut self, cause: Cause) {
        self.dirty = true;
        self.urgent |= cause == Cause::Input;
    }

    fn earliest(&self) -> u64 {
        self.last_ms
            .map_or(0, |last| last.saturating_add(self.interval_ms))
    }

    /// Whether to paint now.
    pub fn due(&self, now_ms: u64) -> bool {
        self.dirty && (self.urgent || now_ms >= self.earliest())
    }

    /// A frame was painted.
    pub fn painted(&mut self, now_ms: u64) {
        self.last_ms = Some(now_ms);
        self.dirty = false;
        self.urgent = false;
    }

    /// How long the edge may sleep: `None` until the next event, `Some(0)`
    /// when a frame is due now.
    pub fn sleep_ms(&self, now_ms: u64) -> Option<u64> {
        if !self.dirty {
            return None;
        }
        if self.urgent {
            return Some(0);
        }
        Some(self.earliest().saturating_sub(now_ms))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_asks_for_no_wake_and_input_is_painted_at_once() {
        let mut clock = FrameClock::new(FRAME_INTERVAL_MS);
        assert_eq!(clock.sleep_ms(5), None);
        clock.painted(100);
        clock.mark(Cause::Input);
        assert!(clock.due(101));
        assert_eq!(clock.sleep_ms(101), Some(0));
    }

    #[test]
    fn a_stream_flood_paints_at_most_once_per_interval() {
        let mut clock = FrameClock::new(FRAME_INTERVAL_MS);
        let mut frames = 0;
        for now in 0..1_000_u64 {
            clock.mark(Cause::Stream);
            if clock.due(now) {
                clock.painted(now);
                frames += 1;
            }
        }
        assert_eq!(frames, 59);
        assert!(frames <= 60);
        clock.mark(Cause::Stream);
        assert_eq!(clock.sleep_ms(999), Some(4));
    }
}
