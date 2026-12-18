//! Whether a failed request may be sent again. A decision, so it is a pure
//! function with its law stated (proof filed, see the issue named in the
//! provider module).
//!
//! Law (`retry_only_before_the_response`): a request is sent again only
//! when no byte of a response body was received, fewer than [`ATTEMPTS`]
//! were made, and the failure is one where the provider provably did not
//! start the work: the connection never opened, or the provider answered
//! with a status that says so (429 that is not an exhausted quota, 500,
//! 502, 503, 504). Everything else, a timeout after the request left, a cut
//! stream, any 4xx, is final, so there is never a hidden second charge.
//! The wait is the provider's `Retry-After` (capped) or a fixed doubling:
//! no jitter, so a run is the same run.
use std::time::Duration;

/// Requests made at most, the first included.
pub const ATTEMPTS: u8 = 3;
/// The longest wait the provider can ask for.
pub const MAX_WAIT: Duration = Duration::from_secs(30);

/// How a request failed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    /// The connection did not open: nothing was sent.
    Connect,
    /// The provider answered with this status before any stream. `quota`:
    /// the error body says the account has no quota left.
    Status {
        code: u16,
        quota: bool,
        wait: Option<Duration>,
    },
    /// Anything else: the request may have been received.
    Other,
}

/// How long to wait before attempt `made + 1`, or `None` for final.
/// `body_started`: any byte of a response body arrived.
pub fn admit(made: u8, failure: Failure, body_started: bool) -> Option<Duration> {
    if body_started || made >= ATTEMPTS {
        return None;
    }
    let backoff = Duration::from_secs(1u64 << made.min(5));
    match failure {
        Failure::Connect => Some(backoff),
        Failure::Status { code, quota, wait } => {
            let safe = matches!(code, 429 | 500 | 502 | 503 | 504) && !(code == 429 && quota);
            safe.then(|| wait.map_or(backoff, |asked| asked.min(MAX_WAIT)))
        }
        Failure::Other => None,
    }
}
