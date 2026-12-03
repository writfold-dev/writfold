//! The note saying which citations `stale` checked and found fresh (#339).
//! A fresh citation has no row, so without it a run with nothing stale
//! printed only its trailer. One line, naming the first [`NAMED`] fresh
//! citations by target and place and counting the rest; JSON gains the
//! note only. Not given under `--offline`, which does not check most kinds.
use crate::stale::{Checked, Cite, Verdict};

/// The fresh citations the note names before `+N more`.
pub const NAMED: usize = 3;

/// The note, when at least one citation was found fresh.
pub fn note(cites: &[Cite], checked: &[Checked], offline: bool) -> Option<String> {
    if offline {
        return None;
    }
    let fresh: Vec<&Cite> = cites
        .iter()
        .zip(checked)
        .filter(|(_, c)| matches!(c.verdict, Verdict::Fresh))
        .map(|(cite, _)| cite)
        .collect();
    if fresh.is_empty() {
        return None;
    }
    let named: Vec<String> = fresh
        .iter()
        .take(NAMED)
        .map(|c| format!("{} @{}:{}", super::stale::target(&c.raw), c.path, c.line))
        .collect();
    let more = fresh.len().saturating_sub(NAMED);
    let rest = match more {
        0 => String::new(),
        n => format!(" (+{n} more)"),
    };
    Some(format!(
        "{} of {} checked citation(s) found fresh: {}{rest}",
        fresh.len(),
        cites.len(),
        named.join(", ")
    ))
}
