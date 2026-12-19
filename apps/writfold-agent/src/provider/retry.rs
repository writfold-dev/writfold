//! Whether a failed request may be sent again. The decision is the proved
//! kernel `writfold_core::native::retry::admit` (law
//! `retry_only_before_the_response`, `proofs/Calculus/Retry.lean`): a request
//! is sent again only when no byte of a response body was received, fewer
//! than [`ATTEMPTS`] were made, and the failure is one where the provider
//! provably did not start the work. This module only gives the answer as a
//! [`Duration`].
use std::time::Duration;

pub use writfold_core::native::retry::Failure;
#[cfg(test)]
pub use writfold_core::native::retry::{ATTEMPTS, MAX_WAIT_S};

/// How long to wait before attempt `made + 1`, or `None` for final.
/// `body_started`: any byte of a response body arrived.
pub fn admit(made: u8, failure: Failure, body_started: bool) -> Option<Duration> {
    writfold_core::native::retry::admit(made, failure, body_started).map(Duration::from_secs)
}
