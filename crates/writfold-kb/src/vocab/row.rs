//! The row a record is shown as, and the two answers built of rows when a
//! target names no record or several (#1391: moved below their users).
use crate::emit::{Answer, Row};
use crate::error::Result;
use crate::index::query::{self, Rec};
use crate::layout::Kind;
use crate::session::Session;
use crate::time::{self, Aged};

/// Shared by every unknown answer.
pub const BOUNDARY: &str = "absence in the KB is not evidence of absence in the world; check the sources, then record what you find";

/// The authored vocabulary of a kind's status field. Values outside it are
/// kept as opaque text and flagged, never rejected.
pub(crate) fn vocabulary(kind: &str) -> &'static [&'static str] {
    match kind {
        "asset" => &["active", "deprecated", "retired"],
        "relationship" => &["confirmed", "disputed", "explicit", "inferred", "retired"],
        "decision" => &[
            "accepted",
            "applied",
            "deferred",
            "draft",
            "landing",
            "proposed",
            "regressed",
            "rejected",
            "superseded",
            "verified",
        ],
        "ticket" => &[
            "blocked",
            "done",
            "in-progress",
            "investigating",
            "n/a",
            "todo",
        ],
        "investigation" => &["abandoned", "concluded", "monitoring", "open"],
        "signature" => &[
            "confirmed",
            "fix-in-progress",
            "fixed",
            "known-error",
            "retired",
            "suspected",
        ],
        _ => &[],
    }
}

/// What the asset's own two values say at `now`.
pub(crate) fn aged(rec: &Rec, now: i64) -> Aged {
    let (verified, ttl) = (rec.said("verified_at"), rec.said("ttl"));
    time::aged(verified.as_deref(), ttl.as_deref(), now)
}

/// The static row kind for a stored kind name.
pub fn kind_label(kind: &str) -> &'static str {
    Kind::parse(kind).map_or("record", Kind::as_str)
}

/// The standard row for a record, with its vocabulary and TTL flags. The
/// `vocab=` flag is the record's fit as `kb vocab check` judges it, counted
/// relations included (#382): one fit, read from the one snapshot.
pub fn record_row(session: &Session<'_>, rec: &Rec) -> Row {
    let judged = session.vocabulary().map(|v| {
        let snap =
            (rec.kind == "asset" && crate::vocab::counted::needed(v)).then(|| session.snapshot());
        crate::vocab::places::judge_with(v, &session.conn, rec, snap)
    });
    record_row_with(session, rec, judged.as_ref())
}

/// [`record_row`] for a record already judged against the vocabulary.
pub fn record_row_with(
    session: &Session<'_>,
    rec: &Rec,
    judged: Option<&crate::vocab::places::Judged>,
) -> Row {
    let mut flags = Vec::new();
    if rec.kind == "asset" {
        match aged(rec, session.now) {
            Aged::Past => flags.push("past-ttl".to_owned()),
            Aged::Unverifiable(_) => flags.push("unverifiable".to_owned()),
            Aged::Fresh | Aged::NotJudged => {}
        }
    }
    if let (Some(successor), Some("superseded")) =
        (rec.field("superseded_by"), rec.status.as_deref())
    {
        flags.push(format!("superseded→{successor}"));
    }
    let mut row = Row {
        kind: kind_label(&rec.kind),
        id: rec.id.clone(),
        status: rec.status.clone(),
        text: rec.label(),
        path: Some(rec.path.clone()),
        line: Some(rec.line),
        flags,
        ..Row::default()
    };
    crate::vocab::render::apply(&mut row, rec, judged);
    row
}

/// An ambiguous target: the candidates, and a refusal (exit 3).
pub fn ambiguous(session: &Session<'_>, target: &str, candidates: &[Rec]) -> Answer {
    Answer {
        rows: candidates
            .iter()
            .map(|rec| record_row(session, rec))
            .collect(),
        notes: vec![format!(
            "{target:?} names {} records; pass one ID",
            candidates.len()
        )],
        refused: true,
        ..Answer::default()
    }
}

/// An unknown answer: up to three nearest full-text rows and the boundary
/// note.
pub fn unknown(
    session: &Session<'_>,
    reason: &'static str,
    text: &str,
    kinds: &[&str],
) -> Result<Answer> {
    let mut rows = Vec::new();
    for (id, title, path) in query::nearest(&session.conn, text, 3, kinds)? {
        rows.push(Row {
            kind: "nearest",
            text: title.unwrap_or_default(),
            id,
            path: Some(path),
            ..Row::default()
        });
    }
    Ok(Answer {
        rows,
        notes: vec![BOUNDARY.to_owned()],
        unknown: Some(reason),
        ..Answer::default()
    })
}
