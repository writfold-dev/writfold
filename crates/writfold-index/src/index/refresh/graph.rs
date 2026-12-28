//! Phase B of a refresh: the keys and the edges of the files it derived.
use super::super::derive;
use crate::error::Result;
use std::collections::BTreeSet;
use writfold_core::graph::{Plan, affected, plan};

/// Phase B after a refresh re-derived `count` files: the keys, then the
/// edges of the [`affected`] files as [`plan`] decides; the work done is
/// kept in `meta` for `index status` (#59, #65).
pub(super) fn graph(
    tx: &rusqlite::Transaction<'_>,
    count: usize,
    (rederived, changed): (&[String], &[bool]),
    keyed: &[bool],
) -> Result<()> {
    // The keys are a function of the files' key inputs: when none moved,
    // they and every token's resolution are unchanged.
    let (dups, tokens) = if writfold_core::graph::any(keyed) {
        derive::keys_before(tx)?;
        derive::keys(tx)?;
        derive::moved(tx)?
    } else {
        Default::default()
    };
    let refs: BTreeSet<&String> = (rederived.iter().zip(changed))
        .filter(|(_, c)| **c)
        .map(|(p, _)| p)
        .collect();
    let files: BTreeSet<&String> = refs.iter().copied().chain(&dups).chain(&tokens).collect();
    let files: Vec<&String> = files.into_iter().collect();
    let marks: Vec<bool> = files
        .iter()
        .map(|p| affected(refs.contains(p), dups.contains(*p), tokens.contains(*p)))
        .collect();
    let (word, (deleted, written)) = match plan(&marks) {
        Plan::Skip => ("skip", (0, 0)),
        Plan::Delta => {
            let chosen: Vec<String> = (files.iter().zip(&marks))
                .filter(|(_, a)| **a)
                .map(|(p, _)| (*p).clone())
                .collect();
            ("delta", derive::of(tx, &chosen)?)
        }
    };
    let note = format!(
        "files={count} keys={} graph={word} affected={} edges-deleted={deleted} edges-written={written}",
        if writfold_core::graph::any(keyed) {
            "moved"
        } else {
            "same"
        },
        marks.iter().filter(|a| **a).count()
    );
    tx.prepare_cached("INSERT OR REPLACE INTO meta(key, value) VALUES ('last_refresh', ?1)")?
        .execute([note])?;
    Ok(())
}
