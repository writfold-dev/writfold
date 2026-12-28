//! The substring tier: the trigram index names the files that may contain a
//! text, and their stored ID, title and body decide it.
use super::{Hit, contains, missing, snapshot};
use crate::error::Result;
use crate::index::grams;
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
pub(crate) fn holds(value: &str, text: &str) -> bool {
    contains(value.split('\0').next().unwrap_or_default(), text)
}

/// Files whose ID, title or body contains `text` (three characters or
/// more): ID hits, then title hits, then body hits, each by ID and path.
/// Containment is [`holds`].
///
/// The index is asked once, for rowids alone: a file that contains the text
/// holds each of its trigrams ([`grams`]), so no hit is outside those rows.
/// The ID, title and path of each are read from `names`, which loads no
/// text. A body is the word table's stored one (`fts_content`: `c3`), read
/// in ID order and only until the rows are full.
pub fn substring(conn: &Connection, text: &str, limit: usize) -> Result<Vec<Hit>> {
    if text.chars().count() < 3 {
        return Ok(Vec::new());
    }
    let Some(expression) = grams::expression(text) else {
        return Ok(Vec::new());
    };
    let _snapshot = snapshot(conn)?;
    let candidates = candidates(conn, &expression)?;
    let mut rows = Rows {
        text,
        path: conn.prepare_cached("SELECT path FROM names WHERE row = ?1")?,
        body: conn.prepare_cached("SELECT c3 FROM fts_content WHERE id = ?1")?,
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

/// The rows of the files that hold every trigram of an expression.
pub(crate) fn named(conn: &Connection, expression: &str) -> rusqlite::Result<Vec<i64>> {
    conn.prepare_cached("SELECT rowid FROM tri WHERE tri MATCH ?1")?
        .query_map([expression], |r| r.get(0))?
        .collect()
}

/// The rows the index names, by ID in byte order as SQLite's BINARY
/// collation sorts it.
fn candidates(conn: &Connection, expression: &str) -> Result<Vec<Candidate>> {
    let rows = named(conn, expression)?;
    let mut name = conn.prepare_cached("SELECT id, title FROM names WHERE row = ?1")?;
    let mut found = Vec::with_capacity(rows.len());
    for row in rows {
        let (id, title) = name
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
    body: CachedStatement<'a>,
}

impl Rows<'_> {
    /// `candidate` as a hit of `tier`, when its column holds the text.
    fn hit(&mut self, tier: Tier, candidate: &Candidate) -> Result<Option<Hit>> {
        let (id, row, title) = candidate;
        let found = match tier {
            Tier::Id => holds(id, self.text),
            Tier::Title => title.as_deref().is_some_and(|t| holds(t, self.text)),
            Tier::Body => {
                let body: Option<String> =
                    self.body.query_row([row], |r| r.get(0)).map_err(missing)?;
                body.is_some_and(|b| holds(&b, self.text))
            }
        };
        let path: Option<String> = match found {
            true => Some(self.path.query_row([row], |r| r.get(0)).map_err(missing)?),
            false => None,
        };
        Ok(path.map(|path| Hit {
            id: id.clone(),
            title: title.clone(),
            path,
        }))
    }
}
