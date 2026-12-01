//! `writfold kb vocab check --since REV` (#278): for each asset and
//! relationship whose state word differs between REV and the work tree,
//! the way of that edge in the lifecycle its kind or relation names
//! ([`writfold_core::life::way_of`]). An edge the table does not list, a
//! change out of a final state, and a `past` edge with no matching
//! `writfold_change` on the record are `!vocab=off-table`. This is how a
//! hand edit or a catalog patch is seen: neither is ever refused. A REV
//! that is not in this clone makes the judgment `untyped
//! (history-not-local)`: missing history is not evidence of a change. A
//! record that did not exist at REV is not judged. Git reads and rows are
//! tested IO; the way is the kernel's.
use super::places::{Owner, owner};
use super::places_rel::Table;
use super::{Lifecycle, Vocabulary};
use crate::emit::{Answer, More};
use crate::error::{KbError, Result};
use crate::index::query::{self, Rec};
use crate::session::Session;
use crate::workspace::{CANCELLED, budgets};
use serde_json::{Value, json};
use writfold_core::life::{Way, way_of};
use writfold_runtime::git::{KbRepository, kb_commit};

/// Why an edge is off the table, or `None` when it is on it.
fn off_table(l: &Lifecycle, (from, to): (&str, &str), record: &Value) -> Option<String> {
    let pair = |list: &[(String, String)]| list.iter().any(|(a, b)| a == from && b == to);
    let finals = l.finals.iter().any(|f| f == from);
    let way = way_of(finals, false, pair(&l.edges), pair(&l.past));
    let on_record = || {
        let held = record.get("writfold_change");
        let said = |key: &str| held.and_then(|c| c.get(key)).and_then(Value::as_str);
        said("from") == Some(from) && said("to") == Some(to)
    };
    match way {
        Way::None if finals => Some(format!("{from} is final in lifecycle {}", l.name)),
        Way::None => Some(format!("lifecycle {} lists no such change", l.name)),
        Way::Past if !on_record() => Some(format!(
            "lifecycle {} takes it only on the record, and the record has no writfold_change for it",
            l.name
        )),
        _ => None,
    }
}

/// The key of the state word and the lifecycle named for `rec`.
fn table<'a>(v: &'a Vocabulary, rec: &Rec) -> Option<(&'static str, &'a Lifecycle)> {
    let (key, named) = match rec.kind.as_str() {
        "asset" => match owner(&v.kinds, &rec.field("kind")?) {
            Owner::Read(k) => ("lifecycle", k.lifecycle.as_deref()?),
            _ => return None,
        },
        _ => match owner(&v.relations, &rec.field("type")?) {
            Owner::Read(r) => ("status", r.lifecycle.as_deref()?),
            _ => return None,
        },
    };
    match Table::of(v, Some(named)) {
        Table::Declared(l) => Some((key, l)),
        _ => None,
    }
}

/// The state word a record's file held at REV, `None` for a record that
/// did not exist there (or whose file did not read then).
fn then(bytes: &[u8], key: &str) -> Option<String> {
    let value: Value = serde_json::from_slice(bytes).ok()?;
    match value.get(key) {
        Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_owned()),
        None if key == "status" => Some("explicit".to_owned()),
        _ => None,
    }
}

/// Say on a record's row (its own, when the plain check listed it) that
/// its state word left the table.
fn mark(answer: &mut Answer, session: &Session<'_>, rec: &Rec, line: String, l: &Lifecycle) {
    let at = &l.at;
    let more = More {
        label: "vocab",
        text: line.clone(),
        path: Some(at.path.clone()),
        line: Some(at.line).filter(|n| *n > 0),
        ..More::default()
    };
    let said = json!({"fit": "off-table", "place": "state", "word": rec.status,
        "path": at.path, "line": Some(at.line).filter(|n| *n > 0), "why": line});
    if !answer.rows.iter().any(|r| r.id == rec.id) {
        let fresh = crate::verbs::record_row_with(session, rec, None);
        answer.rows.push(fresh);
    }
    if let Some(row) = answer.rows.iter_mut().find(|r| r.id == rec.id) {
        row.flags.push("vocab=off-table".to_owned());
        row.more.push(more);
        row.extra.push(("off_table", said));
    }
}

/// The answer of `vocab check --since REV`: the plain check, and the
/// records whose state word left its table since REV.
pub fn answer(session: &Session<'_>, rev: &str) -> Result<Answer> {
    let mut answer = super::check::answer(session)?;
    let Some(v) = session.vocabulary() else {
        return Ok(answer);
    };
    let (Some(git), Some(repo)) = (session.git.as_ref(), session.ws.repo.as_ref()) else {
        return Err(KbError::Refused(
            "vocab check --since needs a KB under Git".into(),
        ));
    };
    let reads = KbRepository {
        git_dir: &repo.git_dir,
        work_tree: Some(&repo.work_tree),
    };
    let Some(commit) = kb_commit(git, reads, rev, budgets()?, &CANCELLED)? else {
        answer.unknown = Some("history-not-local");
        answer.flagged = true;
        answer.notes.push(format!(
            "{rev} is not in this clone, so state changes since it cannot be judged (untyped: history-not-local)"
        ));
        return Ok(answer);
    };
    let clause = "kind IN ('asset', 'relationship') ORDER BY kind, id";
    let recs = query::records(&session.conn, clause, &[])?;
    let paths: Vec<String> = recs
        .iter()
        .map(|r| format!("{}{}", repo.prefix, r.path))
        .collect();
    let names: Vec<&str> = paths.iter().map(String::as_str).collect();
    let before = crate::write::span::blobs(git, &repo.git_dir, commit.as_str(), &names)?;
    let mut count = 0usize;
    for (rec, old) in recs.iter().zip(before) {
        let Some((key, l)) = table(v, rec) else {
            continue;
        };
        let (Some((_, bytes)), Some(now)) = (old, rec.status.as_deref()) else {
            continue;
        };
        let Some(was) = then(&bytes, key) else {
            continue;
        };
        let record: Value = serde_json::from_str(&rec.extra).unwrap_or(Value::Null);
        if was == now {
            continue;
        }
        if let Some(why) = off_table(l, (&was, now), &record) {
            let line = format!("{was} -> {now} since {rev}; {why}");
            mark(&mut answer, session, rec, line, l);
            count += 1;
        }
    }
    answer.words.push(("off-table", count.to_string()));
    answer.trailer_json.push(("off-table", json!(count)));
    answer.flagged |= count > 0;
    Ok(answer)
}
