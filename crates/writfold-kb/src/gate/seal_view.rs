//! Caught-share weak-gate floor, retry disclosure, and held-out verdict
//! formatting for sealed gates (#1889). Re-exported from [`super::seal`].
use super::receipt::Receipt;
use super::seal::{load, verify_manifest};
use super::status::{Filings, Judged};
use crate::emit::{More, Row};
use crate::workspace::Workspace;
use writfold_core::gate::sealed::{
    CatchFloor, RetryNote, SealVerdict, catch_floor, retry_note, show_details,
};
use writfold_core::gate::{Outcome, State};

/// Honest weak-gate floor report for local (touched-region) caught share of
/// planted mistakes (#1889), decided by the proved [`catch_floor`] kernel.
pub fn format_catch_share(caught: u32, planted: u32) -> Option<String> {
    let pct = if planted > 0 {
        u64::from(caught).saturating_mul(100) / u64::from(planted)
    } else {
        0
    };
    match catch_floor(caught, planted) {
        CatchFloor::Unmeasured => None,
        CatchFloor::WeakFloor => Some(format!(
            "local caught share {caught}/{planted} ({pct}%) — weak-gate floor warning (<25%): check misses most local mistakes"
        )),
        CatchFloor::AboveFloor => Some(format!(
            "local caught share {caught}/{planted} ({pct}%) — clears weak-gate floor (does not rule out structural or ordering bugs)"
        )),
    }
}

/// Count prior failed receipts for `gate` before the deciding passing receipt
/// and format the retry disclosure via the proved [`retry_note`] kernel.
pub fn format_retry(receipts: &[&Receipt], passed: bool) -> Option<String> {
    let prior_failures = receipts
        .iter()
        .filter(|r| r.outcome == Outcome::Fail)
        .count();
    let count = u32::try_from(prior_failures).unwrap_or(u32::MAX);
    match retry_note(passed, count) {
        RetryNote::Clean | RetryNote::NotPassed => None,
        RetryNote::AfterFailures(1) => Some("passed after 1 failed attempt".to_owned()),
        RetryNote::AfterFailures(n) => Some(format!("passed after {n} failed attempts")),
    }
}

/// Render a gate verdict respecting held-out visibility via the proved
/// [`show_details`] kernel: held-out checks show only `pass`/`fail` to
/// non-operators, never the check body or diagnostic details.
pub fn render_verdict(
    gate_id: &str,
    outcome: Outcome,
    held_out: bool,
    is_operator: bool,
    details: &str,
) -> String {
    let word = outcome.name();
    if !show_details(held_out, is_operator) {
        return format!("held-out gate {gate_id}: {word}");
    }
    if details.is_empty() {
        format!("gate {gate_id}: {word}")
    } else {
        format!("gate {gate_id}: {word} ({details})")
    }
}

/// Summary lines for `gate status` / end-of-run account for one sealed gate.
pub fn status_notes(ws: &Workspace, run: &str, gate_id: &str) -> Vec<String> {
    let Some(manifest) = load(ws, run) else {
        return Vec::new();
    };
    let Some(entry) = manifest.gates.iter().find(|g| g.gate == gate_id) else {
        return Vec::new();
    };
    let mut notes = Vec::new();
    let (verdict, changed) = verify_manifest(&manifest, gate_id);
    if verdict == SealVerdict::Voided {
        notes.push(format!(
            "seal voided: check file(s) modified during work ({})",
            changed.join(", ")
        ));
    } else if verdict == SealVerdict::Intact {
        notes.push(format!(
            "sealed ({} check file(s) intact{})",
            entry.files.len(),
            if entry.held_out { ", held-out" } else { "" }
        ));
    }
    if let Some(share) = format_catch_share(entry.caught, entry.planted) {
        notes.push(share);
    }
    notes
}

/// Append retry-disclosure and sealed-gate status notes to a `gate status`
/// row.
pub(crate) fn append_row_notes(row: &mut Row, judged: &Judged<'_>, filings: &Filings, repo: &str) {
    let d = &judged.definition;
    let gate_receipts: Vec<&Receipt> = filings
        .parsed()
        .into_iter()
        .filter(|(_, r)| r.gate == d.id && r.repo == repo)
        .map(|(_, r)| r)
        .collect();
    if let Some(retry) = format_retry(&gate_receipts, judged.state == State::Satisfied) {
        row.more.push(More {
            label: "note",
            text: retry,
            ..More::default()
        });
    }
    if let Ok(ws) = crate::workspace::discover(Some(&filings.root), &filings.root) {
        for note in status_notes(&ws, &filings.run, &d.id) {
            row.more.push(More {
                label: "note",
                text: note,
                ..More::default()
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catch_share_and_retry_and_held_out_formatting() {
        assert_eq!(format_catch_share(0, 0), None);
        let weak = format_catch_share(2, 12).unwrap_or_default();
        assert!(weak.contains("weak-gate floor warning (<25%)"), "{weak}");
        let above = format_catch_share(9, 10).unwrap_or_default();
        assert!(
            above.contains("does not rule out structural or ordering bugs"),
            "{above}"
        );
        let hidden = render_verdict("secret", Outcome::Fail, true, false, "assert x == 42");
        assert_eq!(hidden, "held-out gate secret: fail");
        assert!(!hidden.contains("42"));
        let shown = render_verdict("secret", Outcome::Fail, true, true, "assert x == 42");
        assert!(shown.contains("assert x == 42"));
    }
}
