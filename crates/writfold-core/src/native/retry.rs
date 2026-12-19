//! Whether a failed model request may be sent again (#541,
//! `proofs/Calculus/Retry.lean`). The provider adapter reads the failure
//! and the clock; this decides.
//!
//! Law `retry_only_before_the_response`: a request is sent again only when
//! no byte of a response body was received, fewer than [`ATTEMPTS`] were
//! made, and the failure is one where the provider provably did not start
//! the work: the connection never opened, or it answered with a status that
//! says so (429 that is not an exhausted quota, 500, 502, 503, 504).
//! Everything else, a timeout after the request left, a cut stream, any
//! other status, is final, so there is never a hidden second charge. The
//! wait is the provider's `Retry-After` capped at [`MAX_WAIT_S`], else a
//! fixed doubling: no jitter, so a run is the same run.
//!
//! Laws (each a theorem in `Calculus.Retry`, linked by `admit_implements`):
//! `retry_only_before_the_response`, `no_retry_after_body`,
//! `attempts_bounded`, `quota_is_final`, `unsafe_status_final`,
//! `other_is_final`, `wait_bounded`, `honours_retry_after`.

/// Requests made at most, the first included.
pub const ATTEMPTS: u8 = 3;
/// The longest wait the provider can ask for, in seconds.
pub const MAX_WAIT_S: u64 = 30;

/// How a request failed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    /// The connection did not open: nothing was sent.
    Connect,
    /// The provider answered with this status before any stream. `quota`:
    /// the error body says the account has no quota left. `wait`: the
    /// provider's `Retry-After`, in seconds.
    Status {
        code: u16,
        quota: bool,
        wait: Option<u64>,
    },
    /// Anything else: the request may have been received.
    Other,
}

/// The fixed doubling, in seconds, after `made` attempts (no jitter).
fn backoff(made: u8) -> u64 {
    match made {
        0 => 1,
        1 => 2,
        2 => 4,
        3 => 8,
        4 => 16,
        _ => 32,
    }
}

/// A status that says the provider did not start the work.
fn safe_status(code: u16, quota: bool) -> bool {
    match code {
        429 => !quota,
        500 | 502 | 503 | 504 => true,
        _ => false,
    }
}

/// How many seconds to wait before attempt `made + 1`, or `None` for final.
/// `body_started`: any byte of a response body arrived.
pub fn admit(made: u8, failure: Failure, body_started: bool) -> Option<u64> {
    if body_started || made >= ATTEMPTS {
        return None;
    }
    match failure {
        Failure::Connect => Some(backoff(made)),
        Failure::Status { code, quota, wait } => {
            if !safe_status(code, quota) {
                return None;
            }
            match wait {
                None => Some(backoff(made)),
                Some(asked) => Some(if asked < MAX_WAIT_S {
                    asked
                } else {
                    MAX_WAIT_S
                }),
            }
        }
        Failure::Other => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(code: u16, quota: bool, wait: Option<u64>) -> Failure {
        Failure::Status { code, quota, wait }
    }

    #[test]
    fn only_a_failure_that_provably_did_not_start_the_work_is_retried() {
        assert_eq!(admit(1, Failure::Connect, false), Some(2));
        for code in [429, 500, 502, 503, 504] {
            assert!(
                admit(1, status(code, false, None), false).is_some(),
                "{code}"
            );
        }
        for code in [200, 301, 400, 401, 403, 404, 408, 409, 422, 501, 505, 599] {
            assert_eq!(admit(0, status(code, false, None), false), None, "{code}");
        }
        assert_eq!(admit(0, status(429, true, None), false), None);
        assert_eq!(admit(0, status(500, true, None), false), Some(1));
        assert_eq!(admit(0, Failure::Other, false), None);
    }

    #[test]
    fn the_response_or_the_third_attempt_ends_it() {
        for failure in [Failure::Connect, status(503, false, Some(1))] {
            assert_eq!(admit(0, failure, true), None);
            assert_eq!(admit(2, failure, true), None);
            assert!(admit(2, failure, false).is_some());
            for made in [3, 4, 255] {
                assert_eq!(admit(made, failure, false), None);
            }
        }
    }

    #[test]
    fn the_wait_is_retry_after_capped_or_a_fixed_doubling() {
        for (made, waited) in [(0, 1), (1, 2), (2, 4)] {
            assert_eq!(admit(made, Failure::Connect, false), Some(waited));
        }
        for (asked, waited) in [(0, 0), (7, 7), (30, 30), (31, 30), (u64::MAX, 30)] {
            assert_eq!(
                admit(0, status(429, false, Some(asked)), false),
                Some(waited)
            );
        }
    }
}
