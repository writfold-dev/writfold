//! Full-text tiers over the index: BM25 over the word table, substring and
//! typo-tolerant matches over the trigram table.
//!
//! The trigram table (`tri`) records which trigrams a file holds and keeps
//! no text: substrings are asked of it and tested on the stored text
//! (`substring`). Typo candidates are every indexed file's ID and title
//! (never its body, which a typo is never judged on), compared here by edit
//! distance; an option whose length alone puts it beyond the tolerance is
//! never compared.
use super::query::match_expression;
use crate::error::Result;
use rusqlite::{Connection, OptionalExtension, Transaction};
use std::collections::BTreeSet;

mod substring;
pub use substring::substring;
pub(crate) use substring::{holds, named};

/// One full-text hit: the indexed ID (a record ID or `doc:<path>`), its
/// title and path.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Hit {
    pub id: String,
    pub title: Option<String>,
    pub path: String,
}

/// A body line a full-text hit matched: its 1-based number and its text.
pub type Marked = Option<(u32, String)>;

/// The body of one matching row, its matches marked.
const LINE: &str =
    "SELECT highlight(fts, 3, char(2), char(3)) FROM fts WHERE fts MATCH ?1 AND rowid = ?2";

/// The bytes of a body `highlight()` is given at once, in whole lines. Its
/// work is the body's length times the matches in it, which for a body of
/// 5 MB that holds a common word was 2 s (#1533).
const PART: usize = 16 << 10;

/// One part of a long body, tokenized as `fts` tokenizes (`schema`).
const PARTS: &str = "CREATE VIRTUAL TABLE IF NOT EXISTS temp.find_part \
     USING fts5(body, tokenize = 'porter unicode61 remove_diacritics 2')";

/// Whether the body of a row holds a word at all, asked of the index.
const HELD: &str = "SELECT 1 FROM fts WHERE fts MATCH ?1 AND rowid = ?2";

const PART_LINE: &str =
    "SELECT highlight(find_part, 0, char(2), char(3)) FROM temp.find_part WHERE find_part MATCH ?1";

/// BM25 over ID, title, summary and body (weighted in that order), best
/// first; ties by ID and path. With `every`, a hit holds every word of the
/// text; otherwise any one. Each hit carries the body line of the first
/// word FTS5 matched there (`highlight()`), which under the stemming
/// tokenizer need not contain the query's word (`migrating` finds
/// "migrations"); `None` when only the ID, title or summary matched.
pub fn ranked(
    conn: &Connection,
    text: &str,
    every: bool,
    limit: usize,
) -> Result<Vec<(Hit, Marked)>> {
    let Some(expression) = match_expression(text) else {
        return Ok(Vec::new());
    };
    let expression = if every {
        expression.replace(" OR ", " AND ")
    } else {
        expression
    };
    ranked_between(conn, &expression, limit, &|| {})
}

/// [`ranked`] for a `MATCH` expression, running `between` after the rows
/// are chosen and before their lines are read (where a test writes).
fn ranked_between(
    conn: &Connection,
    expression: &str,
    limit: usize,
    between: &dyn Fn(),
) -> Result<Vec<(Hit, Marked)>> {
    // The statements read one snapshot: a refresh between them would give
    // the row or the line of another generation, or none.
    let _snapshot = snapshot(conn)?;
    let hits = best(conn, expression, &[], limit)?;
    between();
    // `highlight()` tokenizes a body again and copies its output once for
    // every match, so it is asked only for the rows returned (#1219), and
    // of a long body part by part (#1533).
    let mut found = Vec::with_capacity(hits.len());
    for (row, hit) in hits {
        found.push((hit, marked_line(conn, expression, row)?));
    }
    Ok(found)
}

/// The first line of the body of `row` that `highlight()` marks for
/// `expression`.
fn marked_line(conn: &Connection, expression: &str, row: i64) -> Result<Marked> {
    let body: String = conn
        .prepare_cached("SELECT c3 FROM fts_content WHERE id = ?1")?
        .query_row([row], |r| r.get(0))
        .map_err(missing)?;
    if body.len() > PART {
        // A hit on the ID or title alone would otherwise walk every part.
        let any = expression.replace(" AND ", " OR ");
        let held = conn
            .prepare_cached(HELD)?
            .exists((format!("{{body}} : ({any})"), row))?;
        return match held {
            true => in_parts(conn, &any, &body),
            false => Ok(None),
        };
    }
    let whole: Option<String> = conn
        .prepare_cached(LINE)?
        .query_row((expression, row), |r| r.get(0))
        .map_err(missing)?;
    Ok(whole.as_deref().and_then(marked))
}

/// [`marked_line`] of a long body: its parts in turn, up to the first with a
/// match. A part need not hold every word, so it is asked for any of them:
/// the first mark is the same. A part begins with the last line of the one
/// before: a word of the query that FTS5 reads as several tokens can stand
/// over a line end.
fn in_parts(conn: &Connection, any: &str, body: &str) -> Result<Marked> {
    conn.execute_batch(PARTS)?;
    // Where the part begins, where the one before ended, and the lines
    // ahead of the part.
    let (mut from, mut done, mut before) = (0, 0, 0_u32);
    while done < body.len() {
        let skip = done.saturating_add(PART);
        let end = body.as_bytes().iter().skip(skip).position(|b| *b == b'\n');
        let cut = end.map_or(body.len(), |at| skip.saturating_add(at).saturating_add(1));
        let (_, rest) = body.split_at(from);
        let (part, _) = rest.split_at(cut.saturating_sub(from));
        conn.prepare_cached("DELETE FROM temp.find_part")?
            .execute([])?;
        conn.prepare_cached("INSERT INTO temp.find_part(body) VALUES (?1)")?
            .execute([part])?;
        let found: Option<String> = conn
            .prepare_cached(PART_LINE)?
            .query_row([any], |r| r.get(0))
            .optional()?;
        if let Some((line, text)) = found.as_deref().and_then(marked) {
            return Ok(Some((before.saturating_add(line), text)));
        }
        let last = part.strip_suffix('\n').unwrap_or(part);
        let kept = last.rfind('\n').map_or(0, |at| at.saturating_add(1));
        let (passed, _) = part.split_at(kept);
        let lines = passed.bytes().filter(|b| *b == b'\n').count();
        before = before.saturating_add(u32::try_from(lines).unwrap_or(u32::MAX));
        // A part of one line is not asked twice.
        from = if kept == 0 {
            cut
        } else {
            from.saturating_add(kept)
        };
        if kept == 0 {
            before = before.saturating_add(u32::from(part.ends_with('\n')));
        }
        done = cut;
    }
    Ok(None)
}

/// One snapshot of the index for as long as this is held: the statements
/// see one generation even when a refresh commits between them. A caller
/// already inside a transaction has its snapshot; one begun here ends when
/// dropped, on an error too.
pub(crate) fn snapshot(conn: &Connection) -> Result<Option<Transaction<'_>>> {
    Ok(match conn.is_autocommit() {
        true => Some(conn.unchecked_transaction()?),
        false => None,
    })
}

/// The rows of `fts` that match `expression`, each with its rowid, exactly
/// as `ORDER BY bm25(fts, 10.0, 5.0, 2.0, 1.0), id, path LIMIT limit` gives
/// them; with `kinds`, only rows whose ID is a record of one of those kinds.
///
/// FTS5 loads every column of a row it returns, the body among them. A
/// statement that returns the ID, title and path of every match for the
/// sort therefore reads the whole text of every matching file (#1231). So
/// the match is asked for rowids and scores alone, which reads no row, and
/// the columns are read for the first `limit` scores and the rows that tie
/// with the last of them: no other row can be among the first `limit`. A
/// row's kind is decided on its stored ID (`fts_content.c0` is the `id`
/// column), read without its body.
pub(crate) fn best(
    conn: &Connection,
    expression: &str,
    kinds: &[&str],
    limit: usize,
) -> Result<Vec<(i64, Hit)>> {
    let Some(last) = limit.checked_sub(1) else {
        return Ok(Vec::new());
    };
    let of_kind = match kinds {
        [] => None,
        kinds => {
            let quoted: Vec<String> = kinds.iter().map(|k| format!("'{k}'")).collect();
            let sql = format!(
                "SELECT id FROM records WHERE kind IN ({})",
                quoted.join(",")
            );
            let ids: BTreeSet<String> = conn
                .prepare(&sql)?
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            if ids.is_empty() {
                return Ok(Vec::new());
            }
            Some(ids)
        }
    };
    let mut scored: Vec<(i64, f64)> = conn
        .prepare_cached("SELECT rowid, bm25(fts, 10.0, 5.0, 2.0, 1.0) FROM fts WHERE fts MATCH ?1")?
        .query_map([expression], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    if let Some(ids) = of_kind {
        let mut id = conn.prepare_cached("SELECT c0 FROM fts_content WHERE id = ?1")?;
        let mut kept = Vec::new();
        for (row, score) in scored {
            let found: Option<String> = id.query_row([row], |r| r.get(0)).map_err(missing)?;
            if found.is_some_and(|found| ids.contains(&found)) {
                kept.push((row, score));
            }
        }
        scored = kept;
    }
    // Numeric order, as SQLite sorts a REAL: bm25 gives no NaN.
    let by_score = |a: &f64, b: &f64| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal);
    scored.sort_by(|a, b| by_score(&a.1, &b.1));
    if let Some(cut) = scored.get(last).map(|row| row.1) {
        scored.retain(|row| row.1 <= cut);
    }
    let mut columns = conn.prepare_cached("SELECT id, title, path FROM names WHERE row = ?1")?;
    let mut rows = Vec::with_capacity(scored.len());
    for (row, score) in scored {
        let hit = columns.query_row([row], |r| {
            Ok(Hit {
                id: r.get(0)?,
                title: r.get(1)?,
                path: r.get(2)?,
            })
        });
        let hit = hit.map_err(missing)?;
        rows.push((score, row, hit));
    }
    // Text in byte order, as SQLite's BINARY collation sorts it.
    rows.sort_by(|a, b| {
        by_score(&a.0, &b.0)
            .then_with(|| a.2.id.cmp(&b.2.id))
            .then_with(|| a.2.path.cmp(&b.2.path))
    });
    rows.truncate(limit);
    Ok(rows.into_iter().map(|(_, row, hit)| (row, hit)).collect())
}

/// A row the match names and the stored rows do not hold: the index is
/// damaged. FTS5 says so when it reads such a row for a `MATCH`; a read by
/// rowid only finds nothing, which would leave a damaged file in place.
pub(crate) fn missing(error: rusqlite::Error) -> rusqlite::Error {
    match error {
        rusqlite::Error::QueryReturnedNoRows => super::busy::missing_row("the full-text table"),
        other => other,
    }
}

/// The line holding the first `highlight()` marker, markers removed.
fn marked(body: &str) -> Marked {
    let at = body.find('\u{2}')?;
    let (before, after) = body.split_at(at);
    let number = before.matches('\n').count().checked_add(1)?;
    let start = before.rfind('\n').map_or(0, |n| n.saturating_add(1));
    let rest = after.split('\n').next().unwrap_or_default();
    let line = format!("{}{rest}", before.get(start..).unwrap_or_default())
        .replace(['\u{2}', '\u{3}'], "");
    Some((u32::try_from(number).ok()?, line))
}

/// Case-insensitive ASCII containment, as `LIKE` decides it.
pub fn contains(haystack: &str, needle: &str) -> bool {
    haystack
        .to_ascii_lowercase()
        .contains(&needle.to_ascii_lowercase())
}

/// The query's distinct lower-case trigrams.
pub fn trigrams(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.to_lowercase().chars().collect();
    let mut found: Vec<String> = chars.windows(3).map(|w| w.iter().collect()).collect();
    found.sort();
    found.dedup();
    found
}

/// Optimal string alignment distance (one transposition counts once).
pub use writfold_core::diag::distance;

/// The edits a query of this length may carry and still match.
pub fn tolerance(text: &str) -> usize {
    if text.chars().count() <= 8 { 1 } else { 2 }
}

/// How close a candidate's ID or title comes to `query`, as (edits,
/// part, matched text): part 0 is the whole string, 1 a word or a run of
/// as many words as the query has.
pub fn closeness(query: &str, candidate: &str) -> (usize, u8, String) {
    near(query, candidate, usize::MAX).unwrap_or((usize::MAX, 1, String::new()))
}

/// [`closeness`], when it is at most `bound` edits; `None` otherwise. An
/// option whose length differs from the query's by more than `bound` is
/// never compared (nor built): it is at least that many edits away, so the
/// answer is the same as comparing every option.
pub fn near(query: &str, candidate: &str, bound: usize) -> Option<(usize, u8, String)> {
    let query = query.to_lowercase();
    let length = query.chars().count();
    let width = query.split_whitespace().count().max(1);
    let candidate = candidate.to_lowercase();
    let words: Vec<&str> = candidate
        .split(|c: char| c.is_whitespace() || matches!(c, '/' | ':' | ',' | '(' | ')'))
        .filter(|w| !w.is_empty())
        .collect();
    let fits = |n: usize| n.abs_diff(length) <= bound;
    let mut best: Option<(usize, u8, String)> = None;
    let mut consider = |part: u8, option: &str| {
        let d = distance(&query, option);
        let better = match &best {
            None => true,
            Some((bd, bp, bo)) => (d, part, option) < (*bd, *bp, bo.as_str()),
        };
        if d <= bound && better {
            best = Some((d, part, option.to_owned()));
        }
    };
    if fits(candidate.chars().count()) {
        consider(0, &candidate);
    }
    for word in &words {
        if fits(word.chars().count()) {
            consider(1, word);
        }
    }
    for run in words.windows(width) {
        let chars: usize = run.iter().map(|w| w.chars().count()).sum();
        if fits(chars + run.len() - 1) {
            consider(1, &run.join(" "));
        }
    }
    best
}

/// `hit` as a typo-tolerant hit when its ID or title is near `text`.
fn closest(text: &str, hit: Hit, allowed: usize) -> Option<Near> {
    let by_id = near(text, &hit.id, allowed).map(|(d, part, m)| (d, part * 2, m));
    let by_title = (hit.title.as_deref())
        .and_then(|t| near(text, t, allowed))
        .map(|(d, part, m)| (d, 1 + part, m));
    let (d, part, matched) = match (by_id, by_title) {
        (Some(a), Some(b)) => a.min(b),
        (Some(a), None) | (None, Some(a)) => a,
        (None, None) => return None,
    };
    Some((hit, d, part, matched))
}

/// One typo-tolerant hit: edits, which part matched (0 the whole ID, 1 the
/// whole title, 2 a word of either) and the matched text.
pub type Near = (Hit, usize, u8, String);

/// Typo-tolerant hits for a query of four characters or more: every
/// indexed file whose ID or title is within [`tolerance`] edits of the
/// query; fewest edits first, then whole-ID over whole-title over word
/// matches. Bodies are never read.
pub fn typo(conn: &Connection, text: &str, limit: usize) -> Result<Vec<Near>> {
    if text.chars().count() < 4 || trigrams(text).is_empty() {
        return Ok(Vec::new());
    }
    // Rows are read in batches by rowid and only the near ones kept, so
    // memory is one batch however large the KB (#70). They come from
    // `names`, so no body is loaded for one scan (#1231), and a path is read
    // for the near rows only.
    let allowed = tolerance(text);
    let _snapshot = snapshot(conn)?;
    let mut statement = conn.prepare_cached(
        "SELECT row, id, title FROM names WHERE row > ?1 ORDER BY row LIMIT 4096",
    )?;
    let mut path = conn.prepare_cached("SELECT path FROM names WHERE row = ?1")?;
    let (mut after, mut found): (i64, Vec<Near>) = (i64::MIN, Vec::new());
    loop {
        let batch: Vec<(i64, Hit)> = statement
            .query_map([after], |r| {
                Ok((
                    r.get(0)?,
                    Hit {
                        id: r.get(1)?,
                        title: r.get(2)?,
                        path: String::new(),
                    },
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let Some((last, _)) = batch.last() else {
            break;
        };
        after = *last;
        for (row, hit) in batch {
            if let Some(mut near) = closest(text, hit, allowed) {
                near.0.path = path.query_row([row], |r| r.get(0))?;
                found.push(near);
            }
        }
    }
    found.sort_by(|a, b| (a.1, a.2, &a.0.id, &a.0.path).cmp(&(b.1, b.2, &b.0.id, &b.0.path)));
    found.truncate(limit);
    Ok(found)
}

#[cfg(test)]
mod tests;
