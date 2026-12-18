//! The load test's numbers.

/// The 50th, 95th and 99th percentiles, in microseconds.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spread {
    pub p50: u128,
    pub p95: u128,
    pub p99: u128,
}

pub fn spread(mut all: Vec<u128>) -> Spread {
    all.sort_unstable();
    let at = |pct: usize| {
        let index = all.len().saturating_mul(pct) / 100;
        all.get(index.min(all.len().saturating_sub(1)))
            .copied()
            .unwrap_or(0)
    };
    Spread {
        p50: at(50),
        p95: at(95),
        p99: at(99),
    }
}

/// One run's numbers.
#[derive(Clone, Debug, Default)]
pub struct Report {
    /// What the main agent did: a tool or a streaming answer.
    pub mix: String,
    pub width: usize,
    pub seconds: u64,
    pub frames: u64,
    /// Frames a key asked for at once; the rest are paced stream frames.
    pub key_frames: u64,
    /// Composing and painting one frame.
    pub build: Spread,
    /// Applying one millisecond's views: one engine pass's share.
    pub apply: Spread,
    /// A key's frame: the pass it arrived in plus its frame's build.
    pub key: Spread,
    pub max_bytes: usize,
    /// Bytes of text wrapped over the run.
    pub wrapped_bytes: u64,
}

impl Report {
    /// Paced frames a second, those a key asked for left out.
    pub fn stream_frames_per_second(&self) -> u64 {
        self.frames.saturating_sub(self.key_frames) / self.seconds.max(1)
    }
}
