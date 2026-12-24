//! The substring tier: the trigram index names the files that may contain a
//! text, and their stored rows decide it.
use super::{Hit, contains, missing, snapshot};
use crate::error::Result;
use rusqlite::{CachedStatement, Connection};
use std::collections::BTreeSet;

/// A file the index names for a text: its ID, rowid and title.
type Candidate = (String, i64, Option<String>);

/// Where the text is looked for, in the order the hits are listed.
#[derive(Clone, Copy)]
enum Tier {
    Id,
    Title,
    Body,
}

/// [`contains`] as `LIKE` reads a stored value: ASCII case folded, other
/// characters compared as they are, and nothing from a NUL on.
pub(super) fn holds(value: &str, text: &str) -> bool {
    contains(value.split('\0').next().unwrap_or_default(), text)
}

/// Every window of three characters of `text` as one quoted term, all of
/// them required; `None` when `text` has no window. The tokenizer folds
/// their case as it folds the stored text.
fn every_trigram(text: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut terms: Vec<String> = chars
        .windows(3)
        .map(|w| format!("\"{}\"", w.iter().collect::<String>().replace('"', "\"\"")))
        .collect();
    terms.sort();
    terms.dedup();
    (!terms.is_empty()).then(|| terms.join(" AND "))
}

/// Files whose ID, title or body contains `text` (three characters or
/// more): ID hits, then title hits, then body hits, each by ID and path.
/// Containment is [`holds`], which is what the escaped `LIKE` decided.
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
    let Some(expression) = every_trigram(text) else {
        return Ok(Vec::new());
    };
    let _snapshot = snapshot(conn)?;
    let candidates = candidates(conn, &expression)?;
    let mut rows = Rows {
        text,
        path: conn.prepare_cached("SELECT c3 FROM tri_content WHERE id = ?1")?,
        stored: conn.prepare_cached("SELECT c2, c3 FROM tri_content WHERE id = ?1")?,
    };
    let mut found: Vec<Hit> = Vec::new();
    let mut seen = BTreeSet::new();
    for tier in [Tier::Id, Tier::Title, Tier::Body] {
        for same in candidates.chunk_by(|a, b| a.0 == b.0) {
            if found.len() >= limit {
                break;
            }
            // The hits of one ID are ordered by path.
            let mut hits = Vec::new();
            for candidate in same {
                hits.extend(rows.hit(tier, candidate)?);
            }
            hits.sort_by(|a: &Hit, b| a.path.cmp(&b.path));
            for hit in hits {
                if found.len() < limit && seen.insert(hit.path.clone()) {
                    found.push(hit);
                }
            }
        }
    }
    Ok(found)
}

/// The rows the index names, by ID in byte order as SQLite's BINARY
/// collation sorts it.
fn candidates(conn: &Connection, expression: &str) -> Result<Vec<Candidate>> {
    let rows: Vec<i64> = conn
        .prepare_cached("SELECT rowid FROM tri WHERE tri MATCH ?1")?
        .query_map([expression], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut named = conn.prepare_cached("SELECT c0, c1 FROM tri_content WHERE id = ?1")?;
    let mut found = Vec::with_capacity(rows.len());
    for row in rows {
        let (id, title) = named
            .query_row([row], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(missing)?;
        found.push((id, row, title));
    }
    found.sort();
    Ok(found)
}

/// The reads of a candidate's stored row beyond its ID and title.
struct Rows<'a> {
    text: &'a str,
    path: CachedStatement<'a>,
    stored: CachedStatement<'a>,
}

impl Rows<'_> {
    /// `candidate` as a hit of `tier`, when its column holds the text.
    fn hit(&mut self, tier: Tier, candidate: &Candidate) -> Result<Option<Hit>> {
        let (id, row, title) = candidate;
        let path: Option<String> = match tier {
            Tier::Id if holds(id, self.text) => {
                Some(self.path.query_row([row], |r| r.get(0)).map_err(missing)?)
            }
            Tier::Title if title.as_deref().is_some_and(|t| holds(t, self.text)) => {
                Some(self.path.query_row([row], |r| r.get(0)).map_err(missing)?)
            }
            Tier::Body => {
                let (body, path): (Option<String>, String) = self
                    .stored
                    .query_row([row], |r| Ok((r.get(0)?, r.get(1)?)))
                    .map_err(missing)?;
                body.is_some_and(|b| holds(&b, self.text)).then_some(path)
            }
            Tier::Id | Tier::Title => None,
        };
        Ok(path.map(|path| Hit {
            id: id.clone(),
            title: title.clone(),
            path,
        }))
    }
}
