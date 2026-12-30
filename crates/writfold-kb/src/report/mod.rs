//! Reports about the tool (#878, `docs/rfcs/2026-12-22-agent-reports.md`).
//! A draft is one redacted file in the KB's private Git directory. The verbs
//! draft, list, show, drop and mark one, and none of them sends anything.
//! [`send`] is the one path to the tracker, for the harness's box. Tested,
//! not proved; whether a draft may be posted is
//! `writfold_core::native::report::sendable`, which it asks.
//!
//! [`redact`], [`fingerprint`] and [`denied`] are pure.
mod about;
mod change;
mod find;
mod fingerprint;
mod gh;
mod host;
mod keep;
mod known;
mod posted;
mod prepared;
mod record;
mod redact;
mod secret;
mod send;
mod settings;
mod store;
mod verb;

pub use about::declared;
pub use change::{drop_draft, reword};
pub use fingerprint::fingerprint;
pub use gh::Gh;
pub use host::{Class, Fault, keep_fault};
pub use keep::{Kept, drafts_at, keep, keep_in, waiting};
pub use posted::{LABEL, TRACKER, body, title};
pub use prepared::{Prepared, prepare, unread, verdict};
pub use record::{Kind, Record, SCHEMA, Sighting, Source};
pub use redact::{Known, Redaction, Redactor, redact, secret_shaped};
pub use secret::{secret_values, sign_in_values};
pub use send::{Sent, Settled, Tracker, Unreached, send, settle};
pub use settings::{SETTINGS, SETTINGS_SCHEMA};
pub use store::Drafts;
pub use verb::{CAP, Draft, ReportVerb, execute};
pub use writfold_runtime::contain::own::operator_dir;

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

/// The operator's deny list for reports (#892): a `writfold-deny/1` file
/// with `audience = "report"`. A file that is not there is an error.
pub fn deny_list(path: &std::path::Path) -> std::result::Result<Deny, String> {
    let text = crate::files::text(path).map_err(|why| format!("{}: {why}", path.display()))?;
    let shown = path.display().to_string();
    crate::deliver::config_check::deny("report", &shown, &text)
        .map_err(|report| crate::error::KbError::Definition(Box::new(report)).to_string())
}
