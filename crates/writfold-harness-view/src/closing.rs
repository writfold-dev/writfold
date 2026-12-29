//! How the line that closes a turn begins (#1380): it is the one place that
//! stays in the transcript, so it says how the turn ended.
use crate::line::{Line, Tone};
use writfold_harness::turn::Ended;

const FAILED: &str = "Failed";
const OWED: &str = "Ended with work owed";
const HELD: &str = "Stopped after";
const OUT: &str = "ended: out of requests";
pub(crate) const GOAL: &str = "Ended with the goal open";

/// How a main turn that used up its `allowance` closed (#1581, #1602), and
/// what lets it go on.
pub(crate) fn out_of_requests(allowance: u64) -> String {
    format!("{OUT} ({allowance}) · a prompt goes on")
}

/// How a main turn under an open goal closed at zero requests (#1602).
pub(crate) fn goal_out_of_requests(granted: u64) -> String {
    format!("{OUT} ({granted}) · /goal more 100 goes on")
}

/// The line's first words for a turn that ended `how` after `time`, the
/// last request having failed where `broke`; and whether more facts follow.
/// `how` is none for a start that was slow.
pub(crate) fn begins(how: Option<Ended>, broke: bool, time: &str) -> (String, bool) {
    match how {
        _ if broke => (format!("{FAILED} after {time}"), true),
        Some(Ended::Interrupted) => (format!("Stopped by you after {time}"), true),
        Some(Ended::Unsettled) => (format!("{OWED} after {time}"), true),
        Some(Ended::Declined) => ("Prompt refused".to_owned(), false),
        Some(Ended::Held) => (
            format!("{HELD} {time}: a result could not be recorded"),
            false,
        ),
        Some(Ended::Settled) | None => (format!("Worked for {time}"), true),
    }
}

/// Whether a closing line tells of a turn that did not go well.
pub(crate) fn ill(words: &str) -> bool {
    [FAILED, OWED, HELD, OUT, GOAL]
        .iter()
        .any(|lead| words.starts_with(lead))
}

/// Tone the first words of such a line where it is drawn; a result that
/// could not be recorded is said in that tone throughout.
pub(crate) fn stressed(rows: &mut [Line], words: &str) {
    let (length, tone) = match () {
        () if words.starts_with(OWED) => (OWED.len(), Tone::Warn),
        () if words.starts_with(OUT) => (OUT.len(), Tone::Warn),
        () if words.starts_with(GOAL) => (GOAL.len(), Tone::Warn),
        () if words.starts_with(HELD) => (usize::MAX, Tone::Bad),
        () => (FAILED.len(), Tone::Bad),
    };
    let first = if length == usize::MAX { rows.len() } else { 1 };
    for row in rows.iter_mut().take(first) {
        // The words stand after the row's gutter.
        let at = row.chrome.min(row.text.len());
        let until = at.saturating_add(length).min(row.text.len());
        let parts = (
            row.text.get(..at),
            row.text.get(at..until),
            row.text.get(until..),
        );
        let (Some(gutter), Some(lead), Some(rest)) = parts else {
            continue;
        };
        let mut out = Line::parts(&[(row.tone, gutter), (tone, lead), (row.tone, rest)]);
        (out.chrome, out.joins) = (row.chrome, row.joins);
        *row = out;
    }
}
