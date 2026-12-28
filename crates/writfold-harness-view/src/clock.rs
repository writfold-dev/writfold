//! When to paint. Input is painted at once, in a flood of it as often as an
//! eye can tell; streams share a frame.
//!
//! The clock never sleeps or reads time: the edge tells it `now` and asks.
//! With nothing dirty it asks for no wake at all, so an idle session costs
//! no CPU.

/// The least time between two frames of what comes by itself: 30 a second.
/// A slow line keeps what it was sent, and nothing tells how much waits
/// there, so more frames would only come later (#1793).
pub const STREAM_INTERVAL_MS: u64 = 34;
/// The least time in which three frames come that the operator waits for: at
/// most 60 a second for a key held down or a wheel, and the turn an Enter
/// starts does not wait for the frame of the Enter.
pub const INPUT_PAIR_MS: u64 = 34;

/// Why the scene changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cause {
    /// A key, a paste, a resize, a box that opens: the operator is waiting
    /// for it.
    Input,
    /// Model text, tool output, a status change.
    Stream,
}

/// Frame pacing.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameClock {
    last_ms: Option<u64>,
    /// When the last two frames were painted that the operator waited for,
    /// the older one first.
    asked_ms: [Option<u64>; 2],
    dirty: bool,
    urgent: bool,
}

impl FrameClock {
    /// Something changed.
    pub fn mark(&mut self, cause: Cause) {
        self.dirty = true;
        self.urgent |= cause == Cause::Input;
    }

    /// The first time at which what is dirty may be painted.
    fn earliest(&self) -> u64 {
        let after = |last: Option<u64>, by| last.map_or(0, |last| last.saturating_add(by));
        let [older, _] = self.asked_ms;
        match self.urgent {
            true => after(older, INPUT_PAIR_MS),
            false => after(self.last_ms, STREAM_INTERVAL_MS),
        }
    }

    /// Whether to paint now.
    pub fn due(&self, now_ms: u64) -> bool {
        self.dirty && now_ms >= self.earliest()
    }

    /// A frame was painted.
    pub fn painted(&mut self, now_ms: u64) {
        self.last_ms = Some(now_ms);
        if self.urgent {
            let [_, newer] = self.asked_ms;
            self.asked_ms = [newer, Some(now_ms)];
        }
        self.dirty = false;
        self.urgent = false;
    }

    /// How long the edge may sleep: `None` until the next event, `Some(0)`
    /// when a frame is due now.
    pub fn sleep_ms(&self, now_ms: u64) -> Option<u64> {
        if !self.dirty {
            return None;
        }
        Some(self.earliest().saturating_sub(now_ms))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The times painted in a second in which `causes` marks each ms.
    fn painted(causes: impl Fn(u64) -> Option<Cause>) -> Vec<u64> {
        let mut clock = FrameClock::default();
        let mut frames = Vec::new();
        for now in 0..1_000 {
            if let Some(cause) = causes(now) {
                clock.mark(cause);
            }
            if clock.due(now) {
                clock.painted(now);
                frames.push(now);
            }
        }
        frames
    }

    #[test]
    fn idle_asks_for_no_wake_and_input_is_painted_at_once() {
        let mut clock = FrameClock::default();
        assert_eq!(clock.sleep_ms(5), None);
        clock.painted(100);
        clock.mark(Cause::Input);
        assert!(clock.due(101));
        assert_eq!(clock.sleep_ms(101), Some(0));
    }

    #[test]
    fn a_stream_alone_is_painted_at_most_30_times_a_second() {
        assert_eq!(painted(|_| Some(Cause::Stream)).len(), 30);
        let mut clock = FrameClock::default();
        clock.painted(990);
        clock.mark(Cause::Stream);
        assert_eq!(clock.sleep_ms(999), Some(25));
    }

    /// Whenever it comes between two frames of the stream.
    #[test]
    fn a_key_in_a_stream_waits_for_no_frame_of_the_stream() {
        for at in 200..300 {
            let frames = painted(|now| match now == at {
                true => Some(Cause::Input),
                false => Some(Cause::Stream),
            });
            assert!(frames.contains(&at), "{at}: {frames:?}");
        }
    }

    #[test]
    fn a_flood_of_keys_is_painted_at_most_60_times_a_second() {
        let frames = painted(|_| Some(Cause::Input));
        assert_eq!(frames.len(), 60);
    }

    #[test]
    fn the_turn_an_enter_starts_does_not_wait_for_the_enters_frame() {
        let frames = painted(|now| [500, 502].contains(&now).then_some(Cause::Input));
        assert_eq!(frames, [500, 502]);
    }
}
