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
use crate::emit::{Answer, More};
use crate::error::{KbError, Result};
use crate::index::query::{self, Rec};
use crate::session::Session;
use crate::vocab::chain::Taken;
use crate::vocab::check::Since;
use crate::vocab::places::{Owner, owner};
use crate::vocab::places_rel::Table;
use crate::vocab::{Lifecycle, Vocabulary};
use crate::workspace::{CANCELLED, budgets};
use serde_json::{Value, json};
use writfold_core::life::{Way, way_of};
use writfold_runtime::git::start::Programs;
use writfold_runtime::git::{KbRepository, kb_commit};

/// Why an edge is off the table, or `None` when it is on it.
fn off_table(l: &Lifecycle, (from, to): (&str, &str), record: &Value) -> Option<String> {
    let pair = |list: &[(String, String)]| list.iter().any(|(a, b)| a == from && b == to);
    let finals = l.finals.iter().any(|f| f == from);
    let way = way_of(finals, false, pair(&l.edges), pair(&l.past));
    let held = || record.get("writfold_change");
    let on_record = || {
        let said = |key: &str| held().and_then(|c| c.get(key)).and_then(Value::as_str);
        said("from") == Some(from) && said("to") == Some(to)
    };
    // An edge with `[needs]` is on the table only with the receipts it
    // stood on, or the way past (a `past` edge with its note) (#285).
    let gated = l.needs.iter().any(|n| n.edge.0 == from && n.edge.1 == to);
    let receipts = || {
        let list = held().and_then(|c| c.get("receipts"));
        list.and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty())
    };
    let past_noted = || {
        let note = held().and_then(|c| c.get("note")).and_then(Value::as_str);
        pair(&l.past) && note.is_some_and(|n| !n.is_empty())
    };
    match way {
        Way::None if finals => Some(format!("{from} is final in lifecycle {}", l.name)),
        Way::None => Some(format!("lifecycle {} lists no such change", l.name)),
        Way::Past if !on_record() => Some(format!(
            "lifecycle {} takes it only on the record, and the record has no writfold_change for it",
            l.name
        )),
        _ if gated && !(on_record() && (receipts() || past_noted())) => Some(format!(
            "lifecycle {} needs gates for it, and the record holds no receipts it stood on",
            l.name
        )),
        _ => None,
    }
}

/// How a record's state word is judged since REV.
enum Judge<'a> {
    /// The key of the state word and the lifecycle that read.
    Along(&'static str, &'a Lifecycle),
    /// Its kind or relation, or the lifecycle it names, did not read: a
    /// change cannot be told, so it is untyped.
    Unread,
    /// No lifecycle is named (or no kind is declared): nothing to judge.
    Not,
}

/// How the state word of `rec` is judged.
fn table<'a>(v: &'a Vocabulary, rec: &Rec) -> Judge<'a> {
    let (key, named) = match rec.kind.as_str() {
        "asset" => match rec.field("kind").map(|k| owner(&v.kinds, "", &k)) {
            Some(Owner::Read(k)) => match v.lifecycle_of(k.index) {
                Taken::Named(name, ns) => ("lifecycle", (Some(name), ns)),
                Taken::Nowhere => ("lifecycle", (None, "")),
                Taken::Untold => return Judge::Unread,
            },
            Some(Owner::Unread) => return Judge::Unread,
            _ => return Judge::Not,
        },
        _ => match rec.field("type").map(|t| owner(&v.relations, "", &t)) {
            Some(Owner::Read(r)) => ("status", (r.decl.lifecycle.as_deref(), r.ns)),
            Some(Owner::Unread) => return Judge::Unread,
            _ => return Judge::Not,
        },
    };
    match (named.0, Table::of(v, named.1, named.0)) {
        (Some(_), Table::Declared(l)) => Judge::Along(key, l),
        (Some(_), Table::Unread) => Judge::Unread,
        _ => Judge::Not,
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
        let fresh = crate::vocab::row::record_row_with(session, rec, None);
        answer.rows.push(fresh);
    }
    if let Some(row) = answer.rows.iter_mut().find(|r| r.id == rec.id) {
        row.flags.push("vocab=off-table".to_owned());
        row.more.push(more);
        row.extra.push(("off_table", said));
    }
}

/// The answer of `vocab check --since REV`: the plain check, and the
/// records whose state word left its table since REV. One verdict from
/// [`writfold_core::vocab::conforms`] over both: an off-table change is a
/// misfit (a witness), a change that cannot be judged and history that is
/// not local are untyped, so the word and the exit status agree (#288).
pub fn answer(session: &Session<'_>, rev: &str) -> Result<Answer> {
    let Some(v) = session.vocabulary() else {
        return crate::vocab::check::answer(session);
    };
    let (mut answer, counts) = crate::vocab::check::judged(session, v)?;
    let since = match changes(session, v, rev, &mut answer)? {
        Some((off, unjudged)) => {
            answer.words.push(("off-table", off.to_string()));
            answer.trailer_json.push(("off-table", json!(off)));
            Since { off, unjudged }
        }
        None => Since {
            off: 0,
            unjudged: 1,
        },
    };
    crate::vocab::check::summarise(&mut answer, &counts, since, v);
    Ok(answer)
}

/// The changes since REV that left their table, and those that could not
/// be judged; `None` when REV is not in this clone.
fn changes(
    session: &Session<'_>,
    v: &Vocabulary,
    rev: &str,
    answer: &mut Answer,
) -> Result<Option<(usize, usize)>> {
    let (Some(git), Some(repo)) = (session.git.as_ref(), session.ws.repo.as_ref()) else {
        return Err(KbError::Refused(
            "vocab check --since needs a KB under Git".into(),
        ));
    };
    let reads = KbRepository {
        git_dir: &repo.git_dir,
        work_tree: Some(&repo.work_tree),
        programs: Programs::Off,
    };
    let Some(commit) = kb_commit(git, reads, rev, budgets()?, &CANCELLED)? else {
        answer.unknown = Some("history-not-local");
        answer.notes.push(format!(
            "{rev} is not in this clone, so state changes since it cannot be judged (untyped: history-not-local)"
        ));
        return Ok(None);
    };
    let clause = "kind IN ('asset', 'relationship') ORDER BY kind, id";
    let recs = query::records(&session.conn, clause, &[])?;
    let paths: Vec<String> = recs
        .iter()
        .map(|r| format!("{}{}", repo.prefix, r.path))
        .collect();
    let names: Vec<&str> = paths.iter().map(String::as_str).collect();
    let before = crate::write::span::blobs(git, &repo.git_dir, commit.as_str(), &names)?;
    let (mut off, mut unjudged) = (0usize, 0usize);
    for (rec, old) in recs.iter().zip(before) {
        let (Some((_, bytes)), Some(now)) = (old, rec.status.as_deref()) else {
            continue;
        };
        let judge = table(v, rec);
        let key = match judge {
            Judge::Along(key, _) => key,
            Judge::Unread => {
                if rec.kind == "asset" {
                    "lifecycle"
                } else {
                    "status"
                }
            }
            Judge::Not => continue,
        };
        let Some(was) = then(&bytes, key) else {
            continue;
        };
        if was == now {
            continue;
        }
        let Judge::Along(_, l) = judge else {
            unjudged += 1;
            continue;
        };
        let record: Value = serde_json::from_str(&rec.extra).unwrap_or(Value::Null);
        let why = off_table(l, (&was, now), &record).or_else(|| {
            let held = (rec.id.as_str(), bytes.as_slice(), &record);
            super::vocab_since_receipts::unbacked(session, l, (&was, now), held)
        });
        if let Some(why) = why {
            let line = format!("{was} -> {now} since {rev}; {why}");
            mark(answer, session, rec, line, l);
            off += 1;
        }
    }
    Ok(Some((off, unjudged)))
}
