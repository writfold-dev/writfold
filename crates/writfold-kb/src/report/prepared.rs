//! A draft as the operator is shown it (#890): the title and body exactly as
//! they would be posted, the digest an answer names, and the kernel's verdict
//! ([`sendable`]) on them.
use super::posted;
use super::record::Record;
use super::store::Drafts;
use crate::deliver::checks::Finding;
use crate::deliver::config::Deny;
use crate::error::{KbError, Result};
use sha2::{Digest, Sha256};
use writfold_core::native::approval::Standing;
use writfold_core::native::report::{Facts, Verdict, sendable};

/// A draft as it would be posted.
#[derive(Clone, Debug)]
pub struct Prepared {
    pub record: Record,
    pub title: String,
    pub body: String,
    /// SHA-256 of the title and body: what an answer approves.
    pub digest: String,
    /// The hits of the operator's deny list in them.
    pub findings: Vec<Finding>,
}

fn digest(title: &str, body: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(title.as_bytes());
    hash.update([0]);
    hash.update(body.as_bytes());
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// The bytes of `record`; `read` says whether a person reads them first.
pub(super) fn bytes(record: Record, read: bool, deny: &Deny) -> Prepared {
    let title = posted::title(&record);
    let body = posted::body(&record, read);
    let findings = super::denied(&format!("{title}\n{body}"), deny);
    Prepared {
        digest: digest(&title, &body),
        record,
        title,
        body,
        findings,
    }
}

pub(super) fn existing(drafts: &Drafts, id: &str) -> Result<Record> {
    drafts
        .load(id)?
        .ok_or_else(|| KbError::Refused(format!("no report {id} (see `writfold kb reports`)")))
}

/// The draft as the operator is shown it.
pub fn prepare(drafts: &Drafts, id: &str, deny: &Deny) -> Result<Prepared> {
    Ok(bytes(existing(drafts, id)?, true, deny))
}

/// The same with the body as a post no person read first carries it (#892).
pub fn unread(drafts: &Drafts, id: &str, deny: &Deny) -> Result<Prepared> {
    Ok(bytes(existing(drafts, id)?, false, deny))
}

/// The kernel's verdict on a prepared draft; `answered` when an answer named
/// its digest.
#[must_use]
pub fn verdict(prepared: &Prepared, standing: Standing, answered: bool) -> Verdict {
    let r = &prepared.record;
    let facts = Facts {
        state: r.state,
        ours: r.source == super::record::Source::Builtin,
        denied: !prepared.findings.is_empty(),
        answered,
        secret: r.replaced.iter().any(|(what, _)| what == "secret"),
    };
    sendable(standing, &facts)
}
