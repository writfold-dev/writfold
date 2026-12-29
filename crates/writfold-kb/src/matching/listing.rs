//! `find --where` and `delta --where`: the asset records an expression
//! holds of, in ID order. A row is shown only when every clause is met (a
//! witness); a record with a clause unknown is counted in `undecided`,
//! never shown and never dropped silently; `answer=none` is printed only
//! when `writfold_core::query::any` says unmet, which needs every file
//! read and nothing undecided. Tested IO: the counts are the kernel's.
use super::check::validate;
use super::eval::Evaluator;
use super::expr::{Atom, Expr, parse};
use crate::emit::{Answer, Row};
use crate::error::{KbError, Result};
use crate::index::query;
use crate::session::Session;
use writfold_core::guard::Fact;
use writfold_core::query::expect as verdict;
use writfold_core::query::{Expect, any};

/// The variable `gate run --record ID` sets for the command it runs: the
/// record `@record` stands for (#317).
pub const RECORD_VAR: &str = "WRITFOLD_RECORD";
/// The variable `gate run` sets so `find --where` can report the vocabulary
/// declaration files its answer rested on (#1667).
pub const DECLS_VAR: &str = "WRITFOLD_GATE_DECLS";

/// Read an expression and bind its `@record` to `record`; with no record
/// bound, `@record` is a usage error.
pub fn bind(text: &str, record: Option<&str>) -> Result<Expr> {
    let mut expr = parse(text).map_err(|fault| KbError::Usage(fault.to_string()))?;
    match (expr.record_col(), record) {
        (Some(col), None) => Err(KbError::Usage(format!(
            "--where, column {col}: `@record` needs a record: run it as a gate with `gate run NAME --record ID`"
        ))),
        (Some(_), Some(id)) => {
            expr.bind(id);
            Ok(expr)
        }
        (None, _) => Ok(expr),
    }
}

/// Read and check an expression against the KB's vocabulary.
pub fn read(session: &Session<'_>, text: &str) -> Result<Expr> {
    let record = std::env::var(RECORD_VAR).ok().filter(|r| !r.is_empty());
    let expr = bind(text, record.as_deref())?;
    validate(&expr, session.vocabulary()).map_err(|fault| KbError::Usage(fault.to_string()))?;
    Ok(expr)
}

/// What "none" needs: the asset and relationship records' coverage is
/// whole (every file read, no ID claimed twice, no word that is not text)
/// and the index is current; the one coverage `kb vocab check` counts over
/// (#357, #381).
pub fn whole(session: &Session<'_>) -> Result<bool> {
    Ok(session.snapshot().whole())
}

/// The arguments `find --where` is recorded with: they make the query
/// digest.
pub fn args(text: &str, want: Option<Expect>) -> Vec<String> {
    let mut args = vec![format!("where={text}")];
    match want {
        Some(Expect::None) => args.push("expect=none".into()),
        Some(Expect::Some) => args.push("expect=some".into()),
        None => {}
    }
    args
}

/// `find --where EXPR [--expect none|some]`.
pub fn find_where(session: &Session<'_>, text: &str, want: Option<Expect>) -> Result<Answer> {
    let expr = read(session, text)?;
    let records = whole(session)?;
    let (kinds, relations, lifecycles) = rests_on(&expr);
    let unread = match session.vocabulary() {
        Some(v) => v.unread_files(kinds, relations, lifecycles),
        None => Vec::new(),
    };
    record_declarations(session, (kinds, relations, lifecycles));
    let whole = records && unread.is_empty();
    let eval = Evaluator::new(session, &expr.clauses, records)?;
    let mut rows = Vec::new();
    let mut undecided = 0;
    for rec in query::records(&session.conn, "kind = 'asset' ORDER BY id", &[])? {
        match eval.judge(&rec)? {
            (Fact::Met, via) => {
                let mut row = eval.row(&rec);
                row.matched_on = Some("where");
                row.more.extend(via);
                rows.push(row);
            }
            (Fact::Unknown, _) => undecided += 1,
            (Fact::Unmet, _) => {}
        }
    }
    let mut found = answer(rows, undecided, whole);
    doubt(&mut found, &unread, records);
    if let Some(wanted) = want {
        settle(&mut found, wanted, (undecided, whole));
    }
    Ok(found)
}

/// Judge the listing as a guardrail: the kernel's `expect` over the rows,
/// the undecided and whether the scan was whole. `holds` exits 0; `violated`
/// (the rows are the witnesses) and `unknown` exit 2, so a gate fails.
fn settle(found: &mut Answer, wanted: Expect, (undecided, whole): (usize, bool)) {
    let (word, holds) = match verdict(wanted, found.rows.len(), undecided, whole) {
        Fact::Met => ("holds", true),
        Fact::Unmet => ("violated", false),
        Fact::Unknown => ("unknown", false),
    };
    found.words.push(("expect", word.to_owned()));
    found.expected = Some(holds);
}

const RECORDS_UNREAD: &str =
    "a record file did not read or the index is behind, so none is not told";

/// Which vocabulary directories an expression's verdicts rest on:
/// `fit:` rests on all three, `is:` and `has:` on kinds, `out:` and `in:`
/// on relations and their lifecycles.
fn rests_on(expr: &Expr) -> (bool, bool, bool) {
    let rests = |atom: &Atom| match atom {
        Atom::Fit(_) => (true, true, true),
        Atom::Is(_) | Atom::Has(_) => (true, false, false),
        Atom::Out(..) | Atom::In(..) => (false, true, true),
        _ => (false, false, false),
    };
    let (mut kinds, mut relations, mut lifecycles) = (false, false, false);
    for clause in &expr.clauses {
        let (k, r, l) = rests(&clause.atom);
        (kinds, relations, lifecycles) = (kinds || k, relations || r, lifecycles || l);
    }
    (kinds, relations, lifecycles)
}

/// Hand the loaded vocabulary declarations to an enclosing `gate run` (#1667).
/// Merges with an existing handoff file if a gate command runs more than one
/// query so the union of directories rested on is pinned.
fn record_declarations(session: &Session<'_>, (kinds, relations, lifecycles): (bool, bool, bool)) {
    if !(kinds || relations || lifecycles) {
        return;
    }
    let Some(path) = std::env::var_os(DECLS_VAR).filter(|v| !v.is_empty()) else {
        return;
    };
    let (mut k, mut r, mut l) = (kinds, relations, lifecycles);
    if let Ok(prev) = crate::files::text(std::path::Path::new(&path))
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(&prev)
        && let Some(dirs) = val.get("dirs").and_then(serde_json::Value::as_array)
    {
        for d in dirs.iter().filter_map(serde_json::Value::as_str) {
            match d {
                "kinds" => k = true,
                "relations" => r = true,
                "lifecycles" => l = true,
                _ => {}
            }
        }
    }
    let snap = crate::vocab::load::declarations_snapshot(session.vocabulary(), k, r, l);
    let files: Vec<serde_json::Value> = snap
        .files
        .iter()
        .map(|(p, d)| serde_json::json!({"path": p, "digest": d}))
        .collect();
    let payload = serde_json::json!({
        "dirs": snap.dirs,
        "digest": snap.digest,
        "files": files,
    });
    if let Ok(bytes) = serde_json::to_vec(&payload) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best-effort handoff to enclosing gate run"
        )]
        let _ = std::fs::write(path, bytes);
    }
}

/// An answer that rests on definitions that did not read is partial and
/// names them, and no absence is told from it (#1659).
fn doubt(answer: &mut Answer, unread: &[String], records_whole: bool) {
    if unread.is_empty() {
        return;
    }
    answer.partial = true;
    if records_whole {
        answer.notes.retain(|n| n != RECORDS_UNREAD);
    }
    answer.notes.push(format!(
        "{} did not read: what it declares cannot be told, so none is not told",
        unread.join(", ")
    ));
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
            answer.notes.push(RECORDS_UNREAD.into());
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
    let records = whole(session)?;
    let (kinds, relations, lifecycles) = rests_on(expr);
    let unread = match session.vocabulary() {
        Some(v) => v.unread_files(kinds, relations, lifecycles),
        None => Vec::new(),
    };
    record_declarations(session, (kinds, relations, lifecycles));
    let whole = records && unread.is_empty();
    let eval = Evaluator::new(session, &expr.clauses, records)?;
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
    doubt(&mut answer, &unread, records);
    if skipped > 0 {
        answer.notes.push(format!(
            "{skipped} changed path(s) are not asset records now and were not judged"
        ));
    }
    Ok(answer)
}
