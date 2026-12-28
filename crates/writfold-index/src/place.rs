//! Where one invocation is, when it is, and the form of its answer: what a
//! module below the dispatch may know of a request. The verb, and who
//! writes and contains for it, stay with [`crate::Request`].
use std::path::PathBuf;

/// The place, the clock and the output form of one invocation.
#[derive(Clone, Debug)]
pub struct Place {
    pub kb: Option<PathBuf>,
    pub cwd: PathBuf,
    pub budget: usize,
    pub cursor: Option<String>,
    pub json: bool,
    /// Seconds since the epoch; `None` reads the clock.
    pub now: Option<i64>,
}
