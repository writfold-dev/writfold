//! Reopening a run (#271): a change on the record. Law T's edge out of
//! `closed` (or of a word Writfold does not know) is the way past, so by
//! [`writfold_core::life::change`] it is never the clean passage and, by
//! law L, it needs its reason: `--note TEXT [--by WHO]`. A run that is
//! open is no change. A run with a key is reopened only when no other open
//! run carries the key (#244); the same check runs again under the write
//! lock ([`crate::runs::key::free`]). `close_requires` (#245) is not asked.
use super::close::Verdict;
use crate::error::{KbError, Result};
use crate::index::query::Rec;
use crate::runs;
use crate::session::Session;
use writfold_core::life::{Way, change};
use writfold_core::passage::{Passage, pass};

/// Decide a reopen of `rec` along `way` (law T's edge into `open`).
pub fn decide(session: &Session<'_>, rec: &Rec, way: Way, note: Option<&str>) -> Result<Verdict> {
    let answer = if way == Way::None {
        Passage::Clean
    } else {
        pass(true, &[], true, note.is_some())
    };
    match change(way, answer) {
        Passage::Refused if way == Way::None => Ok(Verdict::Already),
        Passage::Refused => Err(KbError::Refused(format!(
            "run {} is {}; reopening it is a change on the record: add --note TEXT [--by WHO]",
            rec.id,
            was(session, rec)
        ))),
        Passage::Clean | Passage::OnRecord => {
            held(session, rec)?;
            Ok(Verdict::OnRecord(Vec::new()))
        }
    }
}

/// The key of the run, when another open run carries it: refused.
fn held(session: &Session<'_>, rec: &Rec) -> Result<()> {
    let Some((_, map)) = runs::sidecar(session, rec) else {
        return Ok(());
    };
    let Some(key) = map.get("key").and_then(|k| k.as_str()) else {
        return Ok(());
    };
    let found = runs::key::carrying(&session.ws.root, key);
    let others: Vec<String> = runs::key::open(&found)
        .into_iter()
        .filter(|id| *id != rec.id)
        .collect();
    if writfold_core::runs::keyed(others.len()) == writfold_core::runs::Keyed::New {
        return Ok(());
    }
    Err(KbError::Refused(format!(
        "run {} is not reopened: run {} is already open for key {key}; close it first (writfold kb status {} --set closed)",
        rec.id,
        others.join(" and "),
        others.first().map_or("RUN", String::as_str)
    )))
}

/// What the run is and, when it was closed, when and why: `closed
/// (2026-12-02T10:14:00Z: done for now)`.
fn was(session: &Session<'_>, rec: &Rec) -> String {
    let word = runs::state(session, rec);
    let folded = runs::folded(session, rec);
    if let Some((at, note)) = folded.latest_close {
        return match note {
            Some(note) => format!("{word} ({at}: {note})"),
            None => format!("{word} ({at})"),
        };
    }
    let Some((_, map)) = runs::sidecar(session, rec) else {
        return word;
    };
    let text = |key: &str| map.get(key).and_then(|v| v.as_str());
    match (text("closed"), text("closed_note")) {
        (Some(at), Some(note)) => format!("{word} ({at}: {note})"),
        (Some(at), None) => format!("{word} ({at})"),
        _ => word,
    }
}
