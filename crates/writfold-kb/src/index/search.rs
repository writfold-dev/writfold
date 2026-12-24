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
    let hits = conn
        .prepare_cached(RANK)?
        .query_map((expression, limit), |r| {
            let hit = Hit {
                id: r.get(1)?,
                title: r.get(2)?,
                path: r.get(3)?,
            };
            Ok((r.get::<_, i64>(0)?, hit))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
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

/// `text` as a `LIKE` pattern that matches it literally, and whether it
/// needs `ESCAPE '\\'`: only when `text` holds `%`, `_` or the escape
/// character, since FTS5's trigram index does not serve a `LIKE` with an
/// `ESCAPE` clause (it scans instead).
fn literal(text: &str) -> (String, bool) {
    let escaped = text.contains(['%', '_', '\\']);
    let mut out = String::from("%");
    for c in text.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('%');
    (out, escaped)
}

/// Files whose ID, title or body contains `text` (three characters or
/// more): ID and title hits first, then body hits, each by ID and path.
/// The escaped `LIKE` is exactly [`contains`] (ASCII case folded, other
/// characters compared as they are), so no column value is loaded, and
/// reading stops at `limit` rows (#70).
pub fn substring(conn: &Connection, text: &str, limit: usize) -> Result<Vec<Hit>> {
    if text.chars().count() < 3 {
        return Ok(Vec::new());
    }
    let (pattern, escaped) = literal(text);
    let escape = if escaped { " ESCAPE '\\'" } else { "" };
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    for column in ["id", "title", "body"] {
        if found.len() >= limit {
            break;
        }
        let sql = format!(
            "SELECT id, title, path FROM tri WHERE {column} LIKE ?1{escape} ORDER BY id, path"
        );
        let mut statement = conn.prepare_cached(&sql)?;
        let mut rows = statement.query([&pattern])?;
        while let Some(r) = rows.next()? {
            let hit = Hit {
                id: r.get(0)?,
                title: r.get(1)?,
                path: r.get(2)?,
            };
            if seen.insert(hit.path.clone()) {
                found.push(hit);
                if found.len() >= limit {
                    break;
                }
            }
        }
    }
    Ok(found)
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
    // memory is one batch however large the KB (#70).
    let allowed = tolerance(text);
    let mut statement = conn.prepare_cached(
        "SELECT rowid, id, title, path FROM tri WHERE rowid > ?1 ORDER BY rowid LIMIT 4096",
    )?;
    let (mut after, mut found): (i64, Vec<Near>) = (i64::MIN, Vec::new());
    loop {
        let batch: Vec<(i64, Hit)> = statement
            .query_map([after], |r| {
                Ok((
                    r.get(0)?,
                    Hit {
                        id: r.get(1)?,
                        title: r.get(2)?,
                        path: r.get(3)?,
                    },
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let Some((last, _)) = batch.last() else {
            break;
        };
        after = *last;
        found.extend(
            batch
                .into_iter()
                .filter_map(|(_, hit)| closest(text, hit, allowed)),
        );
    }
    found.sort_by(|a, b| (a.1, a.2, &a.0.id, &a.0.path).cmp(&(b.1, b.2, &b.0.id, &b.0.path)));
    found.truncate(limit);
    Ok(found)
}

#[cfg(test)]
mod tests;
