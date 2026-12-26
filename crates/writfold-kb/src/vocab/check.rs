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
pub(super) struct Counts {
    pub fits: usize,
    pub misfit: usize,
    pub untyped: usize,
    pub free: usize,
}

/// The `kb vocab check` answer.
pub fn answer(session: &Session<'_>) -> Result<Answer> {
    let Some(vocabulary) = session.vocabulary() else {
        return Ok(none());
    };
    let (mut answer, counts) = judged(session, vocabulary)?;
    summarise(&mut answer, &counts, Since::default(), vocabulary);
    Ok(answer)
}

/// Every asset and relationship judged: the rows that do not fit, and the
/// counts. The verdict is left to [`summarise`].
pub(super) fn judged(
    session: &Session<'_>,
    vocabulary: &super::Vocabulary,
) -> Result<(Answer, Counts)> {
    let clause = "kind IN ('asset', 'relationship') ORDER BY kind, id";
    let mut counts = Counts::default();
    let mut answer = Answer::default();
    // One snapshot for every record (#357): the counts read the coverage
    // `find --where` reads, and a record file that did not read, or whose
    // ID an earlier file claims, is untyped (law U), never zero.
    let snap = session.snapshot();
    for rec in query::records(&session.conn, clause, &[])? {
        let judged = super::places::judge_with(vocabulary, &session.conn, &rec, Some(snap));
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
    counts.untyped += snap.unread();
    Ok((answer, counts))
}

/// What `vocab check --since` adds to the verdict (#288): each change that
/// left its table is a witness, as a misfit is; each change that could not
/// be judged, and history that is not local, is untyped. The numbers shown
/// stay those of the records.
#[derive(Default, Clone, Copy)]
pub(super) struct Since {
    pub off: usize,
    pub unjudged: usize,
}

/// The verdict word from the counts ([`conforms`]), the numbers, and any
/// declaration that did not read.
pub(super) fn summarise(answer: &mut Answer, c: &Counts, s: Since, v: &super::Vocabulary) {
    let mut verdict = conforms(c.fits, c.misfit + s.off, c.untyped + s.unjudged);
    // A definition that did not read may refuse what nothing that did read
    // refuses (#1659): a misfit stays a witness, `conforms` is not said.
    let unread = v.unread_files(true, true, true);
    if !unread.is_empty() {
        answer.partial = true;
        answer.notes.push(format!(
            "{} did not read: what it declares cannot be told",
            unread.join(", ")
        ));
        if verdict == Fact::Met {
            verdict = Fact::Unknown;
        }
    }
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
    let well = match super::sema::well_formed(v) {
        Fact::Met => "yes",
        Fact::Unmet => "no",
        Fact::Unknown => "unknown",
    };
    answer.trailer_json.push(("well_formed", json!(well)));
    answer.flagged = verdict != Fact::Met;
    let mut report = v.report();
    report.extend(super::sema::of_vocabulary(v));
    report.sort();
    if !v.problems().is_empty() {
        answer.refused = true;
        answer.rows.extend(super::listing::invalid_rows(v));
    }
    // The faults between files are shown, and decide nothing (#291).
    answer.report = Some(report).filter(|r| !r.diagnostics.is_empty());
}

/// The first twelve hex digits, as the trailer shows an identity.
pub fn short(identity: &str) -> String {
    identity.chars().take(12).collect()
}
