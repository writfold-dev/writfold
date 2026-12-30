//! A reopened run on the record (#271): the sidecar keeps the close
//! (`closed`, `closed_note`, …) and gains `reopened`, `reopened_note` and
//! `reopened_by`. Rows show `reopened: TEXT (was closed <stamp>)` while the
//! run is open again; a later close writes `closed*` anew, so the reopen
//! is no longer the latest word and is not shown.
use super::{SIDECAR, dir, sidecar};
use crate::emit::{More, Row};
use crate::index::query::Rec;
use crate::session::Session;
use serde_json::{Value, json};

/// The reopen the sidecar records, when the run is open again.
pub struct Reopened {
    pub path: String,
    pub at: String,
    pub note: String,
    pub by: Option<String>,
    pub was_closed: Option<String>,
}

/// The deciding reopen from write-once state changes (#1776), else the
/// legacy sidecar's reopen unless a close came after it.
pub fn of(session: &Session<'_>, rec: &Rec) -> Option<Reopened> {
    let folded = super::folded(session, rec);
    if folded.has_changes {
        return folded.reopened.map(|r| Reopened {
            path: r.path,
            at: r.at,
            note: r.note,
            by: r.by,
            was_closed: r.was_closed,
        });
    }
    let (_, map) = sidecar(session, rec)?;
    let text = |key: &str| map.get(key).and_then(Value::as_str).map(str::to_owned);
    let at = text("reopened")?;
    let was_closed = text("closed");
    if was_closed
        .as_deref()
        .is_some_and(|closed| closed > at.as_str())
    {
        return None;
    }
    Some(Reopened {
        path: format!("{}/{SIDECAR}", dir(rec)),
        note: text("reopened_note").unwrap_or_default(),
        by: text("reopened_by"),
        at,
        was_closed,
    })
}

/// Add the reopen to a run's row: the continuation line, and the JSON
/// key `reopened` (`at`, `note`, `by`, `was_closed`).
pub fn show(session: &Session<'_>, rec: &Rec, row: &mut Row) {
    let Some(found) = of(session, rec) else {
        return;
    };
    let was = found
        .was_closed
        .as_deref()
        .map_or_else(String::new, |at| format!(" {at}"));
    row.more.push(More {
        label: "reopened",
        text: format!("{} (was closed{was})", found.note),
        path: Some(found.path),
        ..More::default()
    });
    row.extra.push((
        "reopened",
        json!({
            "at": found.at,
            "note": found.note,
            "by": found.by,
            "was_closed": found.was_closed,
        }),
    ));
}
