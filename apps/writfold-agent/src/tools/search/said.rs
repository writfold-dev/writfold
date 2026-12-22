//! What a search says of itself: its rows, what was looked at and what was
//! not, and the step for the rest.
use super::{Asked, Scan, walk};
use crate::tools::read::pinned_at;
use std::path::Path;
use writfold_core::native::receipt::{Found, Skipped, search_cover};
use writfold_harness::tool::{Coverage, Outcome, Receipt, Status};

/// The result: the rows, then what was looked at and the step for the rest.
pub(super) fn outcome(
    want: &Asked,
    (root, tree): (&Path, &Path),
    scan: Scan,
    (ended, none): (Option<walk::Cut>, bool),
) -> Outcome {
    let shown_n = u64::try_from(scan.rows.len()).unwrap_or(u64::MAX);
    let cut = scan
        .total
        .saturating_sub(want.offset)
        .saturating_sub(shown_n);
    let skipped = Skipped {
        too_large: scan.skipped[0],
        not_text: scan.skipped[1],
        unreadable: scan.skipped[2],
        ignored: scan.skipped[3],
    };
    // A walk that ended early left an unknown number: at least one.
    let missed = cut.saturating_add(u64::from(ended.is_some()));
    let found = search_cover(&skipped, missed);
    let left = scan
        .skipped
        .iter()
        .fold(missed, |sum, n| sum.saturating_add(*n));
    let rel = root
        .strip_prefix(tree)
        .ok()
        .and_then(|p| p.to_str())
        .unwrap_or("");
    let rel = if rel.is_empty() { "." } else { rel };
    let at = pinned_at(tree, rel);
    let mut text = scan.rows.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(&format!(
        "# {} of {} {} shown; {} {} files; skipped {} (too_large {}, not_text {}, unreadable {}, ignored {}); matches cut {}\n",
        shown_n,
        scan.total,
        if want.paths_only { "paths" } else { "matches" },
        if want.paths_only { "looked at" } else { "searched" },
        scan.searched,
        skipped.too_large + skipped.not_text + skipped.unreadable + skipped.ignored,
        skipped.too_large,
        skipped.not_text,
        skipped.unreadable,
        skipped.ignored,
        cut
    ));
    let looked = match ended {
        Some(walk::Cut::Entries(n)) => Some((n, "the most one search looks at")),
        Some(walk::Cut::Time(n)) => Some((n, "the time one search has")),
        Some(walk::Cut::Stopped) | None => None,
    };
    if let Some((entries, why)) = looked {
        text.push_str(&format!(
            "# not all of it was searched: it stopped after {entries} entries, {why}; folders nearest the top came first\nnext: search again with \"path\": a folder below {rel}\n"
        ));
    }
    if cut > 0 {
        text.push_str(&format!("next: search {}\n", rest(want, shown_n)));
    }
    // A listing or a filter that matched no file at all.
    let wider = (want.glob.as_deref()).filter(|_| none && ended.is_none());
    if let Some(wider) = wider.and_then(super::scope::wider) {
        text.push_str(&format!(
            "no file here matches {}\nnext: ",
            want.glob.as_deref().unwrap_or("")
        ));
        text.push_str(&super::listing(&wider));
        text.push('\n');
    }
    Outcome {
        did: Vec::new(),
        status: Status::Ok,
        text,
        receipt: Receipt {
            record: None,
            source: Some(format!("{rel}@{at}")),
            coverage: match found {
                Found::Complete => Coverage::Whole,
                Found::Partial => Coverage::Partial { left },
            },
            lines: None,
        },
    }
}

/// The arguments that go on where this result was cut, as the model gives
/// them.
fn rest(want: &Asked, shown: u64) -> serde_json::Value {
    let mut next = serde_json::json!({
        "path": want.root, "limit": want.limit,
        "offset": want.offset.saturating_add(shown),
    });
    if want.paths_only {
        next["paths"] = want.pattern.clone().into();
        return next;
    }
    next["pattern"] = want.pattern.clone().into();
    next["regex"] = want.regex.into();
    if let Some(glob) = &want.glob {
        next["glob"] = glob.clone().into();
    }
    next
}
