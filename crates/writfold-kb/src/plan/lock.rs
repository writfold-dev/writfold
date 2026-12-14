//! The refusal of `plan skip` on a step the run's pin locks
//! (`unskippable`, policy spec 2.4), decided by
//! [`writfold_core::plan::skip_check`]: exit 3, nothing written, the step
//! and what it owes, and where the lock comes from.
use super::{Loaded, show};
use crate::emit::{Answer, More};
use crate::error::Result;
use crate::runs;
use crate::session::Session;

/// The answer of a refused skip of step `at`.
pub(super) fn refused(session: &Session<'_>, loaded: &Loaded, at: usize) -> Result<Answer> {
    let step = &loaded.graph.steps[at];
    let gates = (loaded.judged(session)?)
        .and_then(|mut all| (at < all.len()).then(|| all.swap_remove(at)))
        .unwrap_or_default();
    let mut row = show::step_row(
        step,
        true,
        &gates,
        (!gates.is_empty(), false),
        &loaded.rec.id,
    );
    row.flags.push("locked".into());
    if !row.more.iter().any(|m| m.label == "next") {
        row.more.push(More {
            label: "next",
            text: format!(
                "writfold kb plan advance --run {}, once the step's gates are met",
                crate::emit::shell_word(&loaded.rec.id)
            ),
            ..More::default()
        });
    }
    let (pins, _) = super::pin::read(&session.ws.root, &runs::dir(&loaded.rec), &loaded.rec.id);
    // The lock in force: the first pin's, or the newest repin's.
    let force = super::pin::required_in_force(&pins);
    let source = force.map_or_else(|| "required.toml".to_owned(), |(_, r)| r.source.clone());
    let words = force.map_or_else(Vec::new, |(_, r)| r.unskippable.clone());
    let list = serde_json::to_string(&words)
        .unwrap_or_default()
        .replace(',', ", ");
    let line = std::fs::read_to_string(session.ws.root.join(&source))
        .ok()
        .and_then(|t| {
            t.lines()
                .position(|l| l.trim_start().starts_with("unskippable"))
        })
        .map_or(1, |n| n + 1);
    let pinned = force.map_or_else(String::new, |(p, _)| format!(", pinned @{}:1", p.path));
    let mut answer = Answer {
        refused: true,
        rows: vec![row],
        ..Answer::default()
    };
    answer.notes.push(format!(
        "not skipped: {} is a required step this run cannot skip (unskippable = {list} @{source}:{line}{pinned}); nothing written",
        step.path
    ));
    Ok(answer)
}
