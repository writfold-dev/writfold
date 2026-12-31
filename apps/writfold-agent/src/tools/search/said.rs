//! What a search says of itself: its rows, what was looked at and what was
//! not, and the step for the rest.
use super::{Asked, Scan, walk};
use crate::tools::read::pinned_at;
use std::path::Path;
use writfold_core::native::receipt::{Found, Skipped, search_cover};
use writfold_harness::tool::{Coverage, Outcome, Receipt, Status};
use writfold_harness_view::decide;

/// The result: the rows, then what was looked at and the step for the rest.
pub(super) fn outcome(
    want: &Asked,
    // `apart`: a folder beyond the trees, named whole, where Git is not run.
    (root, tree, apart): (&Path, &Path, bool),
    scan: Scan,
    (ended, none): (Option<(walk::Cut, &str)>, bool),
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
    let whole = root.display().to_string();
    let (rel, at) = match apart {
        true => (whole.as_str(), "worktree".to_owned()),
        false => (rel, pinned_at(tree, rel)),
    };
    let mut text = scan.rows.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(&summary_line(
        want.paths_only,
        (shown_n, scan.total, scan.searched),
        &skipped,
        (cut, ended.is_none()),
    ));
    stopped_early(&mut text, ended, rel);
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
        pictures: Vec::new(),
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

/// The `# ...` summary line beneath search results (#1912).
fn summary_line(
    paths_only: bool,
    (shown_n, total, searched): (u64, u64, u64),
    skipped: &Skipped,
    (cut, finished): (u64, bool),
) -> String {
    let skipped_total = skipped.too_large + skipped.not_text + skipped.unreadable + skipped.ignored;
    let exhausted = if cut == 0 && finished && skipped_total > 0 {
        "; no more pages (partial due to skipped files)"
    } else {
        ""
    };
    format!(
        "# {} of {} {} shown; {} {} files; skipped {} (too_large {}, not_text {}, unreadable {}, ignored {}); matches cut {}{}\n",
        shown_n,
        total,
        if paths_only { "paths" } else { "matches" },
        if paths_only { "looked at" } else { "searched" },
        searched,
        skipped_total,
        skipped.too_large,
        skipped.not_text,
        skipped.unreadable,
        skipped.ignored,
        cut,
        exhausted
    )
}

/// What a walk that ended early says: how far it got, where it was and the
/// step for the rest.
fn stopped_early(text: &mut String, ended: Option<(walk::Cut, &str)>, rel: &str) {
    let (entries, why, at) = match ended {
        Some((walk::Cut::Entries(n), at)) => (n, "the most one search looks at", at),
        Some((walk::Cut::Time(n), at)) => (n, "the time one search has", at),
        Some((walk::Cut::Stopped, _)) | None => return,
    };
    // Where it was, when that was not the top of what was searched.
    let at = match at {
        "" => String::new(),
        at => format!(", in {}/", decide::escape(at)),
    };
    text.push_str(&format!(
        "# not all of it was searched: it stopped after {entries} entries, {why}{at}; folders nearest the top came first\nnext: search again with \"path\": a folder below {rel}\n"
    ));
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
