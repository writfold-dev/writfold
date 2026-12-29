//! `saw` (#1845, #1818): what the writer of a receipt, cover row or
//! statement had seen. A record carries the names of the records of its
//! gate about the same bytes that no other such record named, in its
//! writer's tree when it was written: the heads its writer had.
//!
//! Readers find heads on the whole readable series of that gate and subject
//! through [`writfold_core::order::heads`] (using explicit `saw` links when
//! the field is present, and pre-`saw` consecutive `seq` via `old_saw` when
//! it is absent), and only then ask which heads are about the present bytes.
use super::receipt;
use super::statement::{self, Statement};
use std::collections::{BTreeSet, HashMap};
use writfold_core::order::{Seen, heads as core_heads};

/// Which entries of `series` `(name, seq, saw)` are causal heads through
/// [`writfold_core::order::heads`]: no other entry in `series` saw them.
/// A name in `saw` that is absent from `series` produces no edge, so it
/// answers nothing and hides nothing.
pub(crate) fn causal_heads(
    series: &[(&str, u64, Option<&[String]>)],
    any_unread: bool,
) -> Vec<bool> {
    let index: HashMap<&str, usize> = series
        .iter()
        .enumerate()
        .map(|(i, (name, _, _))| (*name, i))
        .collect();
    let seqs: Vec<u64> = series.iter().map(|(_, seq, _)| *seq).collect();
    let has_saw: Vec<bool> = series.iter().map(|(_, _, saw)| saw.is_some()).collect();
    let mut edges = Vec::new();
    for (by, (_, _, saw)) in series.iter().enumerate() {
        let Some(names) = saw else { continue };
        for name in *names {
            if let Some(&target) = index.get(name.as_str()) {
                edges.push(Seen { by, saw: target });
            }
        }
    }
    core_heads(&seqs, &has_saw, &edges, any_unread)
}

/// The sorted names of the causal heads in `series` `(name, seq, saw, same)`
/// that are about the same bytes (`same == true`).
pub(crate) fn heads_about(
    series: &[(&str, u64, Option<&[String]>, bool)],
    any_unread: bool,
) -> Vec<String> {
    let plain: Vec<(&str, u64, Option<&[String]>)> = series
        .iter()
        .map(|(name, seq, saw, _)| (*name, *seq, *saw))
        .collect();
    let flags = causal_heads(&plain, any_unread);
    let names: BTreeSet<&str> = series
        .iter()
        .zip(flags)
        .filter(|((_, _, _, same), is_head)| *is_head && *same)
        .map(|((name, _, _, _), _)| *name)
        .collect();
    names.into_iter().map(str::to_owned).collect()
}

/// The heads among the receipts that read and are about the same bytes as
/// `like` says: its gate, repository, definition, content and record.
/// Heads are computed on the whole readable series of `(gate, subject,
/// record)` so pre-`saw` records use `old_saw` cleanly.
pub(super) fn receipts(filed: &[super::status::Filed], like: &About<'_>) -> Vec<String> {
    let series: Vec<(&str, u64, Option<&[String]>, bool)> = (filed.iter())
        .filter_map(|f| Some((f.name.as_str(), f.parsed.as_ref().ok()?)))
        .filter(|(_, r)| {
            r.gate == like.gate
                && r.repo == like.subject
                && super::record::bound(like.record, r.record.as_ref())
        })
        .map(|(name, r): (&str, &receipt::Receipt)| {
            let same =
                r.definition == like.definition && r.scope == like.content && r.form == like.form;
            (name, r.seq, r.saw.as_deref(), same)
        })
        .collect();
    heads_about(&series, false)
}

/// `said` with what its writer had seen among the statements about the same
/// bytes, attested, waived and withdrawn alike.
pub fn stamped(filed: &[statement::Filed], mut said: Statement) -> Statement {
    let series: Vec<(&str, u64, Option<&[String]>, bool)> = (filed.iter())
        .filter_map(|f| Some((f.name.as_str(), f.parsed.as_ref().ok()?)))
        .filter(|(_, s)| s.obligation == said.obligation && s.subject == said.subject)
        .map(|(name, s)| {
            let same = s.definition == said.definition
                && s.content == said.content
                && s.form.unwrap_or(1) == said.form.unwrap_or(1);
            (name, s.seq, s.saw.as_deref(), same)
        })
        .collect();
    said.saw = Some(heads_about(&series, false));
    said
}

/// The bytes a receipt is about.
pub struct About<'a> {
    pub gate: &'a str,
    pub subject: &'a str,
    pub definition: &'a str,
    pub content: &'a str,
    pub form: u64,
    /// The KB record it is about (`gate run --record`).
    pub record: Option<&'a super::record::About>,
}

/// The `saw` of a record as read: `None` when absent (a pre-`saw` record
/// judged by its `seq`), `Some(names)` when present as a JSON array.
pub(crate) fn read(value: &serde_json::Value) -> Option<Vec<String>> {
    value
        .get("saw")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::to_owned)
                .collect()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_heads_are_what_no_record_names() {
        let (none, first, both) = (
            Vec::new(),
            vec!["a".to_owned()],
            vec!["b".to_owned(), "c".to_owned()],
        );
        let series = [
            ("a", 1, Some(none.as_slice()), true),
            ("b", 2, Some(first.as_slice()), true),
        ];
        assert_eq!(heads_about(&series, false), ["b"]);
        // Two writers that did not see each other leave two heads, and one
        // that saw both leaves one.
        let forked = [
            ("a", 1, Some(none.as_slice()), true),
            ("c", 2, Some(first.as_slice()), true),
            ("b", 2, Some(first.as_slice()), true),
        ];
        assert_eq!(heads_about(&forked, false), ["b", "c"]);
        let joined = [
            ("a", 1, Some(none.as_slice()), true),
            ("b", 2, Some(first.as_slice()), true),
            ("c", 2, Some(first.as_slice()), true),
            ("d", 3, Some(both.as_slice()), true),
        ];
        assert_eq!(heads_about(&joined, false), ["d"]);
        // An absent `saw` falls back to `old_saw`: 1, 2, 2, 3 leaves both 2s and 3 as heads.
        let pre_saw = [
            ("r1", 1, None, true),
            ("r2a", 2, None, true),
            ("r2b", 2, None, true),
            ("r3", 3, None, true),
        ];
        assert_eq!(heads_about(&pre_saw, false), ["r2a", "r2b", "r3"]);
    }
}
