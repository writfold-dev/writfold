//! The candidates of one file in `mentions`, written where they differ
//! (#1364).
//!
//! A candidate is a token of the file's prose that could be a record's ID
//! (`parse::mention`), kept once with the line it first stands on. The
//! table is keyed by the token, and its index by the file, so a file's
//! candidates are read from the index and only those that came, went or
//! moved to another line are written: a line appended to a file writes the
//! tokens that are new with it.
use crate::model::Reference;
use rusqlite::Transaction;
use std::collections::HashMap;

/// The candidates among a file's references, which `parse` puts last, as
/// (token, line); and the references before them, which an author wrote.
pub fn apart(references: Vec<Reference>) -> (Vec<Reference>, Vec<(String, u32)>) {
    let (candidates, authored): (Vec<_>, Vec<_>) =
        references.into_iter().partition(|r| r.origin == "mention");
    let candidates = candidates.into_iter().map(|r| (r.token, r.line)).collect();
    (authored, candidates)
}

/// Make the candidates of the file whose row in `names` is `file` those of
/// `found`; whether any came, went or moved.
pub fn replace(tx: &Transaction<'_>, file: i64, found: &[(String, u32)]) -> rusqlite::Result<bool> {
    let mut wanted: HashMap<&str, u32> = HashMap::with_capacity(found.len());
    for (token, line) in found {
        wanted.entry(token).or_insert(*line);
    }
    let (mut gone, mut moved) = (Vec::new(), Vec::new());
    {
        let stored = "SELECT token, line FROM mentions INDEXED BY mentions_file WHERE file = ?1";
        let mut statement = tx.prepare_cached(stored)?;
        let mut rows = statement.query([file])?;
        while let Some(row) = rows.next()? {
            let token = row.get_ref(0)?.as_str()?;
            match wanted.remove_entry(token) {
                Some((_, line)) if line == row.get::<_, u32>(1)? => {}
                Some((token, line)) => moved.push((token, line)),
                None => gone.push(token.to_owned()),
            }
        }
    }
    let changed = !(gone.is_empty() && moved.is_empty() && wanted.is_empty());
    let mut delete = tx.prepare_cached("DELETE FROM mentions WHERE token = ?1 AND file = ?2")?;
    for token in &gone {
        delete.execute((token, file))?;
    }
    let mut update =
        tx.prepare_cached("UPDATE mentions SET line = ?1 WHERE token = ?2 AND file = ?3")?;
    for (token, line) in moved {
        update.execute((line, token, file))?;
    }
    let mut insert = tx.prepare_cached("INSERT INTO mentions VALUES (?1, ?2, ?3)")?;
    // In the order of the file, so that equal inputs write equal pages.
    for (token, line) in found {
        if wanted.remove(token.as_str()).is_some() {
            insert.execute((token, file, line))?;
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests;
