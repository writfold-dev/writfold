//! What a read shows of a record's fit: the flags (`vocab=unknown`,
//! `vocab=misfit`, `vocab=untyped`), one `vocab:` line per place that
//! does not fit citing the declaration, and the `vocab` key of `--json`.
//! No row is added, dropped or reordered. Tested.
use super::places::{Judged, Place, builtin_unknown};
use crate::emit::{More, Row};
use crate::index::query::Rec;
use serde_json::{Value, json};
use writfold_core::vocab::Fit;

/// The word a fit is printed as.
pub fn word(fit: Fit) -> &'static str {
    match fit {
        Fit::Free => "free",
        Fit::Fits => "fits",
        Fit::Misfit => "misfit",
        Fit::Untyped => "untyped",
    }
}

/// A place a reader is told of: one that is a misfit or could not be told.
fn shown(place: &Place) -> bool {
    matches!(place.fit, Fit::Misfit | Fit::Untyped)
}

/// The flags of a record: `vocab=unknown` (a state word outside its
/// list, as it has always meant), then its fit when it is not clean.
pub fn flags(rec: &Rec, judged: Option<&Judged>) -> Vec<String> {
    let unknown = match judged {
        Some(j) => j.unknown,
        None => builtin_unknown(rec),
    };
    let mut out = Vec::new();
    if unknown {
        out.push("vocab=unknown".to_owned());
    }
    if let Some(j) = judged.filter(|j| matches!(j.fit, Fit::Misfit | Fit::Untyped)) {
        out.push(format!("vocab={}", word(j.fit)));
    }
    out
}

/// One `vocab:` line per place that does not fit.
pub fn lines(judged: &Judged) -> Vec<More> {
    let line = |p: &Place| More {
        label: "vocab",
        text: p.why.clone(),
        path: Some(p.at.path.clone()),
        line: Some(p.at.line).filter(|n| *n > 0),
        ..More::default()
    };
    judged
        .places
        .iter()
        .filter(|p| shown(p))
        .map(line)
        .collect()
}

/// The `vocab` key of a JSON row: `fit`, `place`, `word`, `path`, `line`
/// for each place that does not fit.
pub fn json_key(judged: &Judged) -> Value {
    let one = |p: &Place| {
        json!({"fit": word(p.fit), "place": p.name, "word": p.word,
            "path": p.at.path, "line": Some(p.at.line).filter(|n| *n > 0)})
    };
    Value::Array(judged.places.iter().filter(|p| shown(p)).map(one).collect())
}

/// Put a record's vocabulary on its row. A record that fits, or that no
/// declaration speaks of, gets nothing.
pub fn apply(row: &mut Row, rec: &Rec, judged: Option<&Judged>) {
    // The vocabulary's flags come first, where `vocab=unknown` always was.
    row.flags.splice(0..0, flags(rec, judged));
    if let Some(j) = judged.filter(|j| matches!(j.fit, Fit::Misfit | Fit::Untyped)) {
        row.more.extend(lines(j));
        row.extra.push(("vocab", json_key(j)));
    }
}
