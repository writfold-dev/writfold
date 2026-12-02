//! `find --where` and `delta --where`: the asset records an expression
//! holds of, in ID order. A row is shown only when every clause is met (a
//! witness); a record with a clause unknown is counted in `undecided`,
//! never shown and never dropped silently; `answer=none` is printed only
//! when `writfold_core::query::any` says unmet, which needs every file
//! read and nothing undecided. Tested IO: the counts are the kernel's.
use super::check::validate;
use super::eval::Evaluator;
use super::expr::{Expr, parse};
use crate::emit::{Answer, Row};
use crate::error::{KbError, Result};
use crate::index::{IndexState, query};
use crate::session::Session;
use crate::verbs::record_row;
use writfold_core::guard::Fact;
use writfold_core::query::any;

/// Read and check an expression against the KB's vocabulary.
pub fn read(session: &Session<'_>, text: &str) -> Result<Expr> {
    let expr = parse(text).map_err(|fault| KbError::Usage(fault.to_string()))?;
    validate(&expr, session.vocabulary()).map_err(|fault| KbError::Usage(fault.to_string()))?;
    Ok(expr)
}

/// Every file read and the index is current: what "none" needs.
pub fn whole(session: &Session<'_>) -> Result<bool> {
    let (_, _, unreadable) = query::scope(&session.conn)?;
    Ok(unreadable == 0 && !matches!(session.index, IndexState::Behind(_)))
}

/// `find --where EXPR`.
pub fn find_where(session: &Session<'_>, text: &str) -> Result<Answer> {
    let expr = read(session, text)?;
    let whole = whole(session)?;
    let eval = Evaluator::new(session, &expr.clauses, whole)?;
    let mut rows = Vec::new();
    let mut undecided = 0;
    for rec in query::records(&session.conn, "kind = 'asset' ORDER BY id", &[])? {
        match eval.judge(&rec)? {
            (Fact::Met, via) => {
                let mut row = record_row(session, &rec);
                row.matched_on = Some("where");
                row.more.extend(via);
                rows.push(row);
            }
            (Fact::Unknown, _) => undecided += 1,
            (Fact::Unmet, _) => {}
        }
    }
    Ok(answer(rows, undecided, whole))
}

/// The counts and the word of a listing: `matched=` and `undecided=`, and
/// `answer=none` or `answer=unknown` when no row is shown.
pub fn answer(rows: Vec<Row>, undecided: usize, whole: bool) -> Answer {
    let shown = rows.len();
    let mut answer = Answer {
        rows,
        ..Answer::default()
    };
    answer.counts = vec![("matched", shown), ("undecided", undecided)];
    match any(shown, undecided, whole) {
        Fact::Unmet => answer.words.push(("answer", "none".to_owned())),
        Fact::Unknown if undecided > 0 => {
            answer.unknown = Some("undecided");
            answer.notes.push(format!(
                "{undecided} records could not be decided (a value or a declaration did not read); none is not told"
            ));
        }
        Fact::Unknown => {
            answer.unknown = Some("incomplete");
            answer.notes.push(
                "a record file did not read or the index is behind, so none is not told".into(),
            );
        }
        Fact::Met if undecided > 0 => {
            answer.partial = true;
            answer.notes.push(format!(
                "{undecided} record(s) could not be decided and are not shown"
            ));
        }
        Fact::Met => {}
    }
    answer
}

/// `delta --where EXPR`: the changed records that match now. A changed
/// path that is not an asset record (or no longer is one) is not judged.
pub fn narrow(session: &Session<'_>, expr: &Expr, changed: Vec<Row>) -> Result<Answer> {
    let whole = whole(session)?;
    let eval = Evaluator::new(session, &expr.clauses, whole)?;
    let (mut rows, mut undecided, mut skipped) = (Vec::new(), 0, 0);
    for row in changed {
        let rec = match row.section {
            Some("records") => query::record(&session.conn, &row.id)?,
            _ => None,
        };
        let Some(rec) = rec.filter(|r| r.kind == "asset") else {
            skipped += 1;
            continue;
        };
        match eval.judge(&rec)? {
            (Fact::Met, via) => {
                let mut row = row;
                row.more.extend(via);
                rows.push(row);
            }
            (Fact::Unknown, _) => undecided += 1,
            (Fact::Unmet, _) => {}
        }
    }
    let mut answer = answer(rows, undecided, whole);
    if skipped > 0 {
        answer.notes.push(format!(
            "{skipped} changed path(s) are not asset records now and were not judged"
        ));
    }
    Ok(answer)
}
