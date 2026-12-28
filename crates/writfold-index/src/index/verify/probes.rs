//! `check substring-probes` (#1235): a few texts searched plainly in every
//! stored ID, title and body, and asked of `tri` as the substring tier asks
//! it. A rebuild computes the trigrams with the function the index was made
//! with, so a comparison with it cannot see a fault in that function; this
//! check calls it for the question only, never to decide what a file holds.
use crate::error::Result;
use crate::index::grams;
use crate::index::search::{holds, named};
use rusqlite::{CachedStatement, Connection, ErrorCode, OptionalExtension};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashSet};

/// The texts taken at places fixed by the index's pin.
const PLACES: usize = 16;

/// What the probes found.
#[derive(Clone, Debug, Default)]
pub struct Probes {
    pub asked: usize,
    /// The first file, in path order, that holds a text the index does not
    /// name it for, or what a damaged index said.
    pub difference: Option<String>,
}

/// Probe `index`. Damage is a finding; every other error is the caller's.
pub fn run(index: &Connection) -> Result<Probes> {
    match probe(index) {
        Err(error) if error.sqlite_error_code() == Some(ErrorCode::DatabaseCorrupt) => Ok(Probes {
            asked: 0,
            difference: Some(error.to_string()),
        }),
        found => Ok(found?),
    }
}

fn probe(index: &Connection) -> rusqlite::Result<Probes> {
    let texts = texts(index)?;
    let mut answers = Vec::with_capacity(texts.len());
    for text in &texts {
        let rows: HashSet<i64> = match grams::expression(text) {
            Some(expression) => named(index, &expression)?.into_iter().collect(),
            None => HashSet::new(),
        };
        answers.push(rows);
    }
    // One body at a time.
    let mut statement = index.prepare(
        "SELECT n.row, n.path, n.id, n.title, f.c3 FROM names n \
         JOIN fts_content f ON f.id = n.row ORDER BY n.path",
    )?;
    let mut rows = statement.query([])?;
    let mut difference = None;
    while let Some(r) = rows.next()? {
        let (row, path): (i64, String) = (r.get(0)?, r.get(1)?);
        let fields: [Option<String>; 3] = [r.get(2)?, r.get(3)?, r.get(4)?];
        let missed = texts.iter().zip(&answers).find(|(text, named)| {
            !named.contains(&row) && fields.iter().flatten().any(|field| holds(field, text))
        });
        if let Some((text, _)) = missed {
            difference = Some(format!("{text:?} in {path}"));
            break;
        }
    }
    Ok(Probes {
        asked: texts.len(),
        difference,
    })
}

/// A number fixed by the index's pin and `at`.
fn place(pin: &str, at: usize) -> usize {
    let digest = Sha256::digest(format!("{pin} {at}"));
    let mut first = [0; 8];
    for (byte, from) in first.iter_mut().zip(digest.iter()) {
        *byte = *from;
    }
    usize::try_from(u64::from_le_bytes(first) >> 1).unwrap_or(0)
}

/// A stored body up to its first NUL, which is as far as the tier reads.
fn body(statement: &mut CachedStatement<'_>, row: i64) -> rusqlite::Result<Vec<char>> {
    let found: Option<Option<String>> = statement.query_row([row], |r| r.get(0)).optional()?;
    let text = found.flatten().unwrap_or_default();
    Ok(text
        .split('\0')
        .next()
        .unwrap_or_default()
        .chars()
        .collect())
}

/// The texts asked: parts of stored bodies of 3 to 12 characters, every
/// other one at the end of its body, where a fault in the trigrams of a
/// field's last bytes shows; a part of characters of two, three and four
/// bytes and one across a line end, where the KB has them; and each of them
/// with its ASCII letters in upper case.
fn texts(index: &Connection) -> rusqlite::Result<Vec<String>> {
    let rows: Vec<i64> = index
        .prepare("SELECT row FROM names ORDER BY path")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let pin: Option<String> = index
        .query_row("SELECT value FROM meta WHERE key = 'pin'", [], |r| r.get(0))
        .optional()?;
    let pin = pin.unwrap_or_default();
    let mut read = index.prepare_cached("SELECT c3 FROM fts_content WHERE id = ?1")?;
    let mut texts = BTreeSet::new();
    // Two places in each of eight files spread over the KB.
    let stride = (rows.len() / (PLACES / 2)).max(1);
    for at in 0..PLACES {
        let file = place(&pin, 0).saturating_add((at / 2).saturating_mul(stride));
        let Some(row) = file.checked_rem(rows.len()).and_then(|i| rows.get(i)) else {
            break;
        };
        let chars = body(&mut read, *row)?;
        let length = (3 + place(&pin, at) % 10).min(chars.len());
        if length < 3 {
            continue;
        }
        let last = chars.len().saturating_sub(length);
        let start = match at % 2 {
            0 => last,
            _ => place(&pin, at.saturating_add(PLACES)) % last.saturating_add(1),
        };
        texts.insert(chars.iter().skip(start).take(length).collect::<String>());
    }
    let wanted: [fn(&[char]) -> bool; 4] = [
        |w| w.iter().all(|c| c.len_utf8() == 2),
        |w| w.iter().all(|c| c.len_utf8() == 3),
        |w| w.iter().all(|c| c.len_utf8() == 4),
        |w| w.get(1) == Some(&'\n'),
    ];
    let mut found: [Option<String>; 4] = Default::default();
    for row in &rows {
        if found.iter().all(Option::is_some) {
            break;
        }
        let chars = body(&mut read, *row)?;
        for (is, slot) in wanted.iter().zip(&mut found) {
            if slot.is_none() {
                *slot = chars.windows(3).find(|w| is(w)).map(|w| w.iter().collect());
            }
        }
    }
    texts.extend(found.into_iter().flatten());
    let upper: Vec<String> = texts.iter().map(|t| t.to_ascii_uppercase()).collect();
    texts.extend(upper);
    Ok(texts.into_iter().collect())
}

#[cfg(test)]
mod tests;
