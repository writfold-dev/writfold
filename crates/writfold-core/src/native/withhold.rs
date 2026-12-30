//! Withholding refused text so a session goes on (#1598,
//! `proofs/Calculus/Withhold.lean`).
//!
//! Four pure decisions:
//! 1. [`classify_status`]: only HTTP 400, 413, and 422 refuse the request
//!    payload itself (not 415, not 401/403/429, not 5xx or transport faults).
//! 2. [`take`]: whether one conversation item's text is replaced with a
//!    withheld line (only unaccepted results, attachments, and notes on a
//!    refusal; never calls, never prompts, never accepted items).
//! 3. [`retry`]: whether the request is sent once more automatically (only on
//!    a refusal, only when at least one item was withheld, and one time only).
//! 4. [`read_witness_valid`]: a withheld `read` was never seen by the model,
//!    so it never witnesses `saw:` and never licenses an edit.

/// Whether an HTTP status code refuses the request payload itself.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HttpStatus {
    /// HTTP 400, 413, or 422: the provider refused the request itself.
    Refused,
    /// Any other status or non-status failure (0, 401, 403, 415, 429, 5xx).
    Other,
}

/// The kind of conversation unit considered for text withholding.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unit {
    /// A tool result (output paired with a call).
    Result,
    /// A file attached with a prompt (`@`).
    Attachment,
    /// A harness note, steering note, or delivered mail.
    Note,
    /// A model tool call: never withheld.
    Call,
    /// An operator prompt: never withheld.
    Prompt,
}

/// Classify an HTTP status code for text withholding: only 400, 413, and 422
/// count as a refusal of the request itself (0 stands for non-HTTP failures
/// such as cut streams, connection errors, or operator stops).
pub fn classify_status(code: u16) -> HttpStatus {
    if code == 400 || code == 413 || code == 422 {
        HttpStatus::Refused
    } else {
        HttpStatus::Other
    }
}

/// Whether `unit`'s text should be replaced with a withheld line after a
/// provider response with `status_code`.
///
/// Only unaccepted results, attachments, and notes are ever withheld, and only
/// on a refusal status (400, 413, 422). Calls, prompts, and accepted items
/// always stay.
pub fn take(unit: Unit, accepted: bool, status_code: u16) -> bool {
    if accepted {
        return false;
    }
    match classify_status(status_code) {
        HttpStatus::Refused => {}
        HttpStatus::Other => return false,
    }
    match unit {
        Unit::Result | Unit::Attachment | Unit::Note => true,
        Unit::Call | Unit::Prompt => false,
    }
}

/// Whether the harness should automatically resend the request once more
/// after withholding `withheld_count` items on `status_code`.
///
/// Retries at most once (`!already_retried`), only on a refusal status, and
/// only when at least one item was withheld.
pub fn retry(status_code: u16, withheld_count: usize, already_retried: bool) -> bool {
    if already_retried {
        return false;
    }
    if withheld_count == 0 {
        return false;
    }
    match classify_status(status_code) {
        HttpStatus::Refused => true,
        HttpStatus::Other => false,
    }
}

/// Whether a recorded `read` still counts as a witness for `saw:file.read:`
/// and as a valid edit view: `false` whenever its text was withheld.
pub fn read_witness_valid(withheld: bool) -> bool {
    !withheld
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_400_413_422_are_refusals() {
        for code in [400, 413, 422] {
            assert_eq!(classify_status(code), HttpStatus::Refused, "{code}");
        }
        for code in [0, 200, 401, 403, 404, 415, 429, 500, 502, 503] {
            assert_eq!(classify_status(code), HttpStatus::Other, "{code}");
        }
    }

    #[test]
    fn take_withholds_only_unaccepted_results_attachments_and_notes_on_refusal() {
        for unit in [Unit::Result, Unit::Attachment, Unit::Note] {
            for code in [400, 413, 422] {
                assert!(take(unit, false, code));
                assert!(!take(unit, true, code));
            }
            for code in [0, 401, 403, 415, 429, 500] {
                assert!(!take(unit, false, code));
            }
        }
        for unit in [Unit::Call, Unit::Prompt] {
            for code in [400, 413, 422] {
                assert!(!take(unit, false, code));
                assert!(!take(unit, true, code));
            }
        }
    }

    #[test]
    fn retry_runs_once_only_when_something_was_withheld_on_refusal() {
        for code in [400, 413, 422] {
            assert!(retry(code, 1, false));
            assert!(!retry(code, 0, false));
            assert!(!retry(code, 1, true));
        }
        for code in [0, 401, 403, 415, 429, 500] {
            assert!(!retry(code, 2, false));
        }
    }

    #[test]
    fn withheld_read_is_never_a_valid_witness() {
        assert!(!read_witness_valid(true));
        assert!(read_witness_valid(false));
    }
}
