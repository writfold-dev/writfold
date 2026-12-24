//! Full-text tiers over the index: BM25 over the word table, substring and
//! typo-tolerant matches over the trigram table.
//!
//! The trigram table uses `detail = none`, under which FTS5 refuses phrase
//! queries, so a multi-trigram `MATCH` is not available. Substrings use
//! `LIKE`, which the trigram tokenizer answers from its index for three or
//! more characters. Typo candidates are every indexed file's ID and title
//! (never its body, which a typo is never judged on), compared here by edit
//! distance; an option whose length alone puts it beyond the tolerance is
//! never compared.
use super::query::match_expression;
use crate::error::Result;
use rusqlite::{Connection, OptionalExtension};
use std::collections::BTreeSet;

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

/// The files a `MATCH` finds, best first, without their lines.
const RANK: &str = "SELECT rowid, id, title, path FROM fts WHERE fts MATCH ?1 \
     ORDER BY bm25(fts, 10.0, 5.0, 2.0, 1.0), id, path LIMIT ?2";

/// The body of one of them, its matches marked.
const LINE: &str =
    "SELECT highlight(fts, 3, char(2), char(3)) FROM fts WHERE fts MATCH ?1 AND rowid = ?2";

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
    // Both statements read one snapshot: a refresh between them would give
    // a line of another generation, or none. A caller already inside a
    // transaction has its snapshot; otherwise the one begun here ends when
    // dropped, on an error too.
    let _snapshot = match conn.is_autocommit() {
        true => Some(conn.unchecked_transaction()?),
        false => None,
    };
    let hits = best(conn, expression, &[], limit)?;
    between();
    // `highlight()` tokenizes a whole body again and copies its output once
    // for every match, so it is asked only for the rows returned. Beside the
    // sort it also ran for every row that was among the best when scanned,
    // returned or not (#1219).
    let mut line = conn.prepare_cached(LINE)?;
    let mut found = Vec::with_capacity(hits.len());
    for (row, hit) in hits {
        let body: Option<String> = line
            .query_row((expression, row), |r| r.get(0))
            .optional()?
            .flatten();
        found.push((hit, body.as_deref().and_then(marked)));
    }
    Ok(found)
}

/// Run `read` on one snapshot of the index: its statements see one
/// generation even when a refresh commits between them. A caller already
/// inside a transaction has its snapshot.
pub(crate) fn snapshot<T>(conn: &Connection, read: impl FnOnce() -> Result<T>) -> Result<T> {
    let own = conn.is_autocommit();
    if own {
        conn.execute_batch("BEGIN DEFERRED")?;
    }
    let found = read();
    if own {
        conn.execute_batch("COMMIT")?;
    }
    found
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
            let found: Option<String> = id.query_row([row], |r| r.get(0)).optional()?.flatten();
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
    let mut columns = conn.prepare_cached("SELECT id, title, path FROM fts WHERE rowid = ?1")?;
    let mut rows = Vec::with_capacity(scored.len());
    for (row, score) in scored {
        let hit = columns.query_row([row], |r| {
            Ok(Hit {
                id: r.get(0)?,
                title: r.get(1)?,
                path: r.get(2)?,
            })
        })?;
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

/// Files whose ID, title or body contains `text` (three characters or
/// more): ID and title hits first, then body hits, each by ID and path.
/// Containment is [`contains`] (ASCII case folded, other characters
/// compared as they are), which is what the escaped `LIKE` decided.
///
/// `tri LIKE` did this in three statements, and for each the index named
/// every file with the text's trigrams anywhere (`detail=none` keeps no
/// column), loaded that file's whole row and tested one column: the body of
/// every candidate was read to test its ID, again for its title, and again
/// for its body (#1234). Here the index is asked once, for rowids alone,
/// which loads no row. A file that contains the text holds each of its
/// trigrams, so no hit is outside those rows. The ID and title of each are
/// read from the stored row (`tri_content`: `c0` the ID, `c1` the title,
/// `c2` the body, `c3` the path) without its body. Bodies are read in ID
/// order and only until the rows are full.
pub fn substring(conn: &Connection, text: &str, limit: usize) -> Result<Vec<Hit>> {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() < 3 {
        return Ok(Vec::new());
    }
    // Every window of three characters as one quoted term: the tokenizer
    // folds case as it does for the stored text.
    let mut terms: Vec<String> = chars
        .windows(3)
        .map(|w| format!("\"{}\"", w.iter().collect::<String>().replace('"', "\"\"")))
        .collect();
    terms.sort();
    terms.dedup();
    let expression = terms.join(" AND ");
    snapshot(conn, || {
        let rows: Vec<i64> = conn
            .prepare_cached("SELECT rowid FROM tri WHERE tri MATCH ?1")?
            .query_map([&expression], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut named = conn.prepare_cached("SELECT c0, c1 FROM tri_content WHERE id = ?1")?;
        let mut stored = conn.prepare_cached("SELECT c2, c3 FROM tri_content WHERE id = ?1")?;
        let mut path = conn.prepare_cached("SELECT c3 FROM tri_content WHERE id = ?1")?;
        // (ID, rowid, title), by ID in byte order as SQLite's BINARY
        // collation sorts it.
        let mut candidates: Vec<(String, i64, Option<String>)> = Vec::with_capacity(rows.len());
        for row in rows {
            let (id, title) = named.query_row([row], |r| Ok((r.get(0)?, r.get(1)?)))?;
            candidates.push((id, row, title));
        }
        candidates.sort();
        let mut found: Vec<Hit> = Vec::new();
        let mut seen = BTreeSet::new();
        for tier in 0..3 {
            for same in candidates.chunk_by(|a, b| a.0 == b.0) {
                if found.len() >= limit {
                    break;
                }
                // Rows of one ID are ordered by path.
                let mut hits = Vec::new();
                for (id, row, title) in same {
                    let path = match tier {
                        0 if contains(id, text) => path.query_row([row], |r| r.get(0))?,
                        1 if title.as_deref().is_some_and(|t| contains(t, text)) => {
                            path.query_row([row], |r| r.get(0))?
                        }
                        2 => {
                            let (body, path): (Option<String>, String) =
                                stored.query_row([row], |r| Ok((r.get(0)?, r.get(1)?)))?;
                            if !body.is_some_and(|b| contains(&b, text)) {
                                continue;
                            }
                            path
                        }
                        _ => continue,
                    };
                    hits.push(Hit {
                        id: id.clone(),
                        title: title.clone(),
                        path,
                    });
                }
                hits.sort_by(|a, b| a.path.cmp(&b.path));
                for hit in hits {
                    if found.len() < limit && seen.insert(hit.path.clone()) {
                        found.push(hit);
                    }
                }
            }
        }
        Ok(found)
    })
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
    // memory is one batch however large the KB (#70). The ID and title come
    // from the trigram table's stored rows (`tri_content`: `c0` the ID, `c1`
    // the title, `c3` the path): a row read through `tri` itself loads its
    // body with it, the whole text of the KB for one scan (#1231). The path
    // lies behind the body in the stored row, so it is read for the near
    // rows only.
    let allowed = tolerance(text);
    let found = snapshot(conn, || {
        let mut statement = conn.prepare_cached(
            "SELECT id, c0, c1 FROM tri_content WHERE id > ?1 ORDER BY id LIMIT 4096",
        )?;
        let mut path = conn.prepare_cached("SELECT c3 FROM tri_content WHERE id = ?1")?;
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
        Ok(found)
    });
    let mut found = found?;
    found.sort_by(|a, b| (a.1, a.2, &a.0.id, &a.0.path).cmp(&(b.1, b.2, &b.0.id, &b.0.path)));
    found.truncate(limit);
    Ok(found)
}

#[cfg(test)]
mod tests;
