//! What the operator does to a draft from the harness (#890): drop it, or
//! change its draft. Neither sends anything.
use super::redact::Redactor;
use super::store::Drafts;
use super::{Draft, known, prepared::existing, verb};
use crate::error::Result;
use crate::session::Session;
use crate::workspace::GitTool;
use std::path::Path;
use writfold_core::native::report::State;

/// A draft that waits is dropped.
pub fn drop_draft(drafts: &Drafts, id: &str) -> Result<()> {
    let _held = drafts.lock()?;
    let mut record = existing(drafts, id)?;
    verb::moved(&mut record, State::Dropped)?;
    drafts.save(&record)
}

/// Puts the four texts of `draft` in place of a waiting draft's, redacted again as a new draft
/// is. The ID stays: it names the fault, not the wording.
pub fn reword(kb: &Path, cwd: &Path, id: &str, draft: &Draft, now: i64) -> Result<()> {
    let ws = crate::workspace::discover(Some(kb), cwd)?;
    let tool = GitTool::locate()?;
    let session = Session::open(&ws, Some(&tool), false, now)?;
    let mut known = known::gather(&session, cwd, draft.home.as_deref())?;
    known.names.extend(draft.login.clone());
    known.home.clone_from(&draft.home);
    known.secrets.clone_from(&draft.secrets);
    verb::checked(draft)?;
    let drafts = super::keep::drafts_of(&ws)?;
    let _held = drafts.lock()?;
    let mut record = existing(&drafts, id)?;
    verb::waiting(&record)?;
    let mut redactor = Redactor::new(&known);
    let mut clean = |text: &str| redactor.text(text.trim());
    record.title = clean(&draft.title);
    record.expected = clean(&draft.expected);
    record.got = clean(&draft.got);
    record.repro = clean(draft.repro.as_deref().unwrap_or_default());
    for (what, n) in redactor.replaced() {
        match record.replaced.iter_mut().find(|(had, _)| had == what) {
            Some((_, total)) => *total = total.saturating_add(n),
            None => record.replaced.push((what.to_owned(), n)),
        }
    }
    drafts.save(&record)
}
