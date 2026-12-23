//! Reports about the tool (#878, `docs/rfcs/2026-12-22-agent-reports.md`).
//! What is here is pure string work, tested and unproved: the redaction a
//! report's text goes through before it is stored, the fingerprint that
//! finds a fault again, and the operator's deny list matched against the
//! redacted text. Nothing here reads a file or opens a connection.
mod find;
mod fingerprint;
mod redact;
mod secret;

pub use fingerprint::fingerprint;
pub use redact::{Known, Redaction, Redactor, redact, secret_shaped};
pub use secret::{secret_values, sign_in_values};

use crate::deliver::checks::{Finding, references};
use crate::deliver::config::Deny;

/// The hits of the operator's deny list in one redacted field: the line, the
/// column and the rule of each, by the code `references.denied` uses. A
/// finding never copies what matched. No list, no hit.
#[must_use]
pub fn denied(text: &str, deny: &Deny) -> Vec<Finding> {
    references(text, deny).findings
}

#[cfg(test)]
mod tests;
