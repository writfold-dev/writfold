//! The excuse checklist (#221, RFC 2026-11-27-claims-in-text, "Binding an
//! Excused row to its block"):
//!
//! ```toml
//! class = "checklist"
//! items_from = "candidate"
//! units = "blocks"
//! ```
//!
//! Its items are the prose blocks of a candidate whose mode names it in
//! `excuse`, each named by the digest of its text ([`name`]: `b-` and 12
//! hex digits), so a row is about one block's bytes: editing the block
//! names another item, the row excuses nothing and the block is bare
//! again. A row is `not-applicable` with a reason (the reviewer's statement
//! that the block makes no checkable claim); `claims.accounted` reads it
//! through the proved `account::member` ([`excused`]). The gate's own status
//! lists no items: `claims.accounted` judges them, candidate by candidate.
use super::cover::Cover;
use super::generated::From;
use crate::defs::{Check, Spanned, Text};
use crate::error::{KbError, Result};
use writfold_core::account::{Member, member};
use writfold_core::checklist::Outcome;

/// The `items_from` value of an excuse checklist.
pub const FROM: &str = "candidate";
/// The lines the definition digest adds.
pub const CANONICAL: &str = "items_from=candidate\nunits=blocks\n";

/// An item's name for a block: `b-` and the first 12 hex digits of the
/// SHA-256 of its text, trimmed.
pub fn name(text: &str) -> String {
    let sha = crate::deliver::candidate::sha(text.trim().as_bytes());
    let hex = sha.strip_prefix("sha256:").unwrap_or(&sha);
    format!("b-{}", hex.get(..12).unwrap_or(hex))
}

/// Whether `item` is a block's name.
pub fn is_name(item: &str) -> bool {
    item.strip_prefix("b-")
        .is_some_and(|h| h.len() == 12 && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// `units` and `empty` beside `items_from = "candidate"`: units must be
/// `blocks`, and an empty candidate needs no excuse, so `empty` is not
/// written.
pub(super) fn check(c: &mut Check<'_>, from: &Spanned<Text>) -> Option<Option<From>> {
    let units = super::generated::closed(c, "units", &["pairs", "blocks"], "pairs")?;
    if units != "blocks" {
        let why = "items_from = \"candidate\" needs units = \"blocks\"".to_owned();
        c.error("value.conflict", Some(from.span), why)
            .label("blocks of a candidate");
        return None;
    }
    if c.not_here(
        "empty",
        "`empty` is not for an excuse checklist".into(),
        "a candidate with no bare block needs no excuse",
    ) {
        return None;
    }
    Some(Some(From {
        gate: String::new(),
        file: String::new(),
        allow_empty: true,
        manifest: None,
        blocks: true,
        each: false,
    }))
}

/// `units = "blocks"` is only for `items_from = "candidate"`.
pub(super) fn pairs_only(c: &mut Check<'_>, units: &str) -> Option<()> {
    if units == "blocks" {
        let why = "units = \"blocks\" needs items_from = \"candidate\"".to_owned();
        c.error("value.conflict", None, why);
        return None;
    }
    Some(())
}

/// An excuse checklist's universe in `gate status`: present, no unit of its
/// own, and covered over none; `claims.accounted` judges its rows.
pub(super) fn universe() -> super::generated::Universe {
    super::generated::Universe {
        present: true,
        ..Default::default()
    }
}

/// Refuse a row an excuse checklist does not take: an item that is not a
/// block's name, or an outcome other than `not-applicable`.
pub(super) fn allowed(c: &super::write::Cover) -> Result<()> {
    if !is_name(&c.item) {
        return Err(KbError::Refused(format!(
            "gate {} takes blocks named b-<12 hex digits>, as claims.accounted prints them; {} is not one",
            c.gate, c.item
        )));
    }
    if c.outcome != Outcome::NotApplicable {
        return Err(KbError::Refused(format!(
            "gate {} takes only not-applicable rows with a reason: a row says the block makes no checkable claim",
            c.gate
        )));
    }
    Ok(())
}

/// An excuse checklist as `claims.accounted` reads it for one run: its id,
/// its definition digest now, and the run's rows of it.
pub struct Excuse {
    pub gate: String,
    definition: String,
    rows: Vec<Cover>,
}

impl Excuse {
    /// The mode's `excuse` gate for the run `rec`: refused unless it is a
    /// checklist with `items_from = "candidate"`.
    pub fn read(
        session: &crate::session::Session<'_>,
        rec: &crate::index::query::Rec,
        gate: &str,
    ) -> Result<Self> {
        let d = crate::gate::discover::find(&session.ws.root, None, gate)?;
        let blocks = (d.checklist.as_ref())
            .and_then(|s| s.generated.as_ref())
            .is_some_and(|g| g.blocks);
        if !blocks {
            return Err(KbError::Refused(format!(
                "the mode's excuse names gate {gate}, which is not a checklist with items_from = \"candidate\" and units = \"blocks\""
            )));
        }
        let rows = super::filed(&session.ws.root, &crate::runs::dir(rec), &rec.id)
            .into_iter()
            .filter_map(|f| f.parsed.ok())
            .filter(|c| c.gate == gate)
            .collect();
        Ok(Excuse {
            gate: gate.to_owned(),
            definition: d.digest,
            rows,
        })
    }

    /// Whether a block with this text is excused; `judged`, it was cited or
    /// tagged, and a judged block is never set aside.
    pub fn excuses(&self, text: &str, judged: bool) -> bool {
        let item = name(text);
        let mine: Vec<&Cover> = self.rows.iter().filter(|r| r.item == item).collect();
        excused(&mine, judged, &self.definition)
    }

    /// The command that excuses a block with this text.
    pub fn command(&self, text: &str) -> String {
        format!(
            "writfold kb gate cover {} {} not-applicable --reason TEXT",
            self.gate,
            name(text)
        )
    }
}

/// Whether the newest row of `gate` for block `item` excuses it: a block
/// that was judged (cited or tagged) is never set aside; a bare one is
/// declared out only by a `not-applicable` row made under `definition`,
/// the gate's definition now (the proved `account::member`).
pub fn excused(rows: &[&Cover], judged: bool, definition: &str) -> bool {
    let newest = rows.iter().max_by_key(|r| r.seq);
    let stated = newest.is_some_and(|r| r.outcome == Outcome::NotApplicable);
    let present = newest.is_some_and(|r| r.definition == definition);
    member(judged, stated, present) == Member::DeclaredOut
}

#[cfg(test)]
mod tests {
    use super::{is_name, name};

    #[test]
    fn a_block_is_named_by_its_trimmed_text() {
        let n = name("  The retry budget is shared.\n");
        assert!(is_name(&n), "{n}");
        assert_eq!(n, name("The retry budget is shared."));
        assert_ne!(n, name("The retry budget is not shared."));
        assert!(!is_name("b-xyz"));
        assert!(!is_name("errors"));
    }
}
