//! `writfold kb vocab check`: every asset and relationship judged against
//! the vocabulary, each that is not `fits` or `free` listed as a row, and
//! the word `vocabulary=conforms|misfit|unknown` that
//! [`writfold_core::vocab::conforms`] gives from the counts. Exit 0 when
//! it conforms, 2 when it does not or cannot be told, 3 when a definition
//! does not read. Without a vocabulary the answer is unknown
//! (`no-vocabulary`): nothing was judged, so nothing conforms. Tested IO.
use crate::emit::Answer;
use crate::error::Result;
use crate::index::query;
use crate::session::Session;
use serde_json::json;
use writfold_core::guard::Fact;
use writfold_core::vocab::{Fit, conforms};

/// What no vocabulary answers, for `kb vocab` and `kb vocab check`.
pub fn none() -> Answer {
    Answer {
        unknown: Some("no-vocabulary"),
        notes: vec![
            "no vocabulary is declared: add .writfold/vocabulary/kinds/<kind>.toml, relations/<type>.toml or lifecycles/<id>.toml".into(),
        ],
        ..Answer::default()
    }
}

/// How many records of each fit.
#[derive(Default)]
struct Counts {
    fits: usize,
    misfit: usize,
    untyped: usize,
    free: usize,
}

/// Records of the two kinds the vocabulary judges whose file did not
/// parse: they cannot be told, so each is untyped.
fn unreadable(session: &Session<'_>) -> usize {
    let sql = "SELECT COUNT(*) FROM files WHERE parse_status <> 'ok' \
               AND (path GLOB 'inventory/assets/*' OR path GLOB 'inventory/relationships/*')";
    let found: rusqlite::Result<i64> = session.conn.query_row(sql, [], |r| r.get(0));
    found.map_or(0, |n| usize::try_from(n).unwrap_or(0))
}

/// The `kb vocab check` answer.
pub fn answer(session: &Session<'_>) -> Result<Answer> {
    let Some(vocabulary) = session.vocabulary() else {
        return Ok(none());
    };
    let clause = "kind IN ('asset', 'relationship') ORDER BY kind, id";
    let mut counts = Counts::default();
    let mut answer = Answer::default();
    for rec in query::records(&session.conn, clause, &[])? {
        let judged = super::places::judge(vocabulary, &session.conn, &rec);
        match judged.fit {
            Fit::Free => counts.free += 1,
            Fit::Fits => counts.fits += 1,
            Fit::Misfit => counts.misfit += 1,
            Fit::Untyped => counts.untyped += 1,
        }
        if matches!(judged.fit, Fit::Misfit | Fit::Untyped) {
            answer
                .rows
                .push(crate::verbs::record_row_with(session, &rec, Some(&judged)));
        }
    }
    counts.untyped += unreadable(session);
    let verdict = conforms(counts.fits, counts.misfit, counts.untyped);
    summarise(&mut answer, &counts, verdict, vocabulary);
    Ok(answer)
}

fn summarise(answer: &mut Answer, c: &Counts, verdict: Fact, v: &super::Vocabulary) {
    let said = match verdict {
        Fact::Met => "conforms",
        Fact::Unmet => "misfit",
        Fact::Unknown => "unknown",
    };
    let judged = c.fits + c.misfit + c.untyped;
    let numbers = [
        ("judged", judged),
        ("fits", c.fits),
        ("misfit", c.misfit),
        ("untyped", c.untyped),
        ("free", c.free),
    ];
    answer.words.push(("vocabulary", said.to_owned()));
    for (name, n) in numbers {
        answer.words.push((name, n.to_string()));
        answer.trailer_json.push((name, json!(n)));
    }
    answer.words.push(("identity", short(&v.identity())));
    answer.flagged = verdict != Fact::Met;
    if !v.problems().is_empty() {
        answer.refused = true;
        answer.report = Some(v.report());
        answer.rows.extend(super::listing::invalid_rows(v));
    }
}

/// The first twelve hex digits, as the trailer shows an identity.
pub fn short(identity: &str) -> String {
    identity.chars().take(12).collect()
}
