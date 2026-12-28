//! The names `find` compares a question with, stored in the form it
//! compares them in (#1242).
//!
//! - `forms`: each name of a record ([`written`], and its aliases at
//!   [`ALIAS`]) under its [`norm`]. A function of `records` and `aliases`,
//!   so it is brought up to date where those are made ([`before`],
//!   [`after`]): the names of the records that changed, and no others.
//! - `heads`: each section's name under its `norm`. A function of one
//!   file's sections, replaced with them ([`heads_put`], [`heads_drop`]).
//! - `words`: `(word, norm)` for each part ([`tokens`]) of each `norm` that
//!   `forms` or `heads` holds, and for no other. A question whose first
//!   part begins no part of a name cannot match that name by prefix
//!   (`writfold_core::find::prefixed` takes a name's part for each of the
//!   question's), so the names to compare are those `words` gives for it.
//!
//! The build and the question call the same `norm`, so they cannot
//! disagree about a form; `index verify` compares all three tables with a
//! rebuild.
use rusqlite::{Connection, Transaction};
use std::collections::BTreeSet;
use writfold_core::find::{norm, tokens};

/// The rank of an alias among a record's names; [`written`] gives 0 to 3.
pub const ALIAS: u8 = 4;

/// A record's own names as written, by rank: the whole ID, the ID after
/// its typed prefix, its last `/` segment, its title.
pub fn written<'a>(id: &'a str, title: Option<&'a str>) -> [Option<&'a str>; 4] {
    let bare = id.split_once(':').map(|(_, rest)| rest);
    [Some(id), bare, id.rsplit('/').next(), title]
}

/// Whether `forms` or `heads` still holds a name of this form.
fn held(conn: &Connection, normed: &str) -> rusqlite::Result<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM forms WHERE norm = ?1) \
               OR EXISTS (SELECT 1 FROM heads WHERE norm = ?1)";
    conn.prepare_cached(sql)?.query_row([normed], |r| r.get(0))
}

/// The parts of a form that a name now has.
fn words_put(conn: &Connection, normed: &str) -> rusqlite::Result<()> {
    let mut insert = conn.prepare_cached("INSERT OR IGNORE INTO words VALUES (?1, ?2)")?;
    for word in tokens(normed) {
        insert.execute((word, normed))?;
    }
    Ok(())
}

/// The parts of each of `forms` go when no name has that form any more.
fn words_drop(conn: &Connection, forms: &BTreeSet<String>) -> rusqlite::Result<()> {
    let mut delete = conn.prepare_cached("DELETE FROM words WHERE word = ?1 AND norm = ?2")?;
    for normed in forms {
        if !held(conn, normed)? {
            for word in tokens(normed) {
                delete.execute((word, normed))?;
            }
        }
    }
    Ok(())
}

/// The sections of `path`, as `build` has just written them, by name.
pub fn heads_put<'a>(
    tx: &Transaction<'_>,
    path: &str,
    names: impl Iterator<Item = &'a str>,
) -> rusqlite::Result<()> {
    let mut insert = tx.prepare_cached("INSERT INTO heads VALUES (?1, ?2, ?3)")?;
    for (ord, name) in names.enumerate() {
        let normed = norm(name);
        insert.execute((&normed, path, ord))?;
        words_put(tx, &normed)?;
    }
    Ok(())
}

/// The rows of `heads` that `path` has, found through its stored
/// sections: call it before they are deleted.
pub fn heads_drop(tx: &Transaction<'_>, path: &str) -> rusqlite::Result<()> {
    let stored = "SELECT ord, name FROM sections WHERE path = ?1 ORDER BY ord";
    let rows: Vec<(i64, String)> = tx
        .prepare_cached(stored)?
        .query_map([path], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut gone = BTreeSet::new();
    let mut delete =
        tx.prepare_cached("DELETE FROM heads WHERE norm = ?1 AND path = ?2 AND ord = ?3")?;
    for (ord, name) in rows {
        let normed = norm(&name);
        delete.execute((&normed, path, ord))?;
        gone.insert(normed);
    }
    words_drop(tx, &gone)
}

/// What the records are called before the keys are recomputed, kept for
/// [`after`].
pub fn before(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch(
        "DROP TABLE IF EXISTS temp.named_before; DROP TABLE IF EXISTS temp.alias_before;
         CREATE TEMP TABLE named_before AS SELECT id, title FROM main.records;
         CREATE TEMP TABLE alias_before AS SELECT DISTINCT record_id, alias FROM main.aliases;",
    )
}

/// One side of what changed in a table of two text columns, the second
/// of which may be absent.
fn pairs(tx: &Transaction<'_>, sql: &str) -> rusqlite::Result<Vec<(String, Option<String>)>> {
    tx.prepare(sql)?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect()
}

/// A record's own names, each as `(norm, rank, form)`.
fn own<'a>(
    id: &'a str,
    title: Option<&'a str>,
) -> impl Iterator<Item = (String, u8, &'a str)> + 'a {
    (0_u8..)
        .zip(written(id, title))
        .filter_map(|(rank, form)| Some((norm(form?), rank, form?)))
}

/// After the keys are recomputed: `forms` and `words` for the records
/// whose ID, title or aliases are not what [`before`] kept. A build from
/// nothing kept nothing, so every record is new to it.
pub fn after(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    const NAMED: &str = "SELECT id, title FROM main.records";
    const WAS_NAMED: &str = "SELECT id, title FROM temp.named_before";
    const ALIASED: &str = "SELECT DISTINCT record_id, alias FROM main.aliases";
    const WAS_ALIASED: &str = "SELECT record_id, alias FROM temp.alias_before";
    let mut gone = BTreeSet::new();
    {
        let mut delete = tx.prepare_cached(
            "DELETE FROM forms WHERE norm = ?1 AND rank = ?2 AND id = ?3 AND form = ?4",
        )?;
        for (id, title) in pairs(tx, &format!("{WAS_NAMED} EXCEPT {NAMED}"))? {
            for (normed, rank, form) in own(&id, title.as_deref()) {
                delete.execute((&normed, rank, &id, form))?;
                gone.insert(normed);
            }
        }
        for (id, alias) in pairs(tx, &format!("{WAS_ALIASED} EXCEPT {ALIASED}"))? {
            let alias = alias.unwrap_or_default();
            let normed = norm(&alias);
            delete.execute((&normed, ALIAS, &id, &alias))?;
            gone.insert(normed);
        }
        let mut insert =
            tx.prepare_cached("INSERT OR IGNORE INTO forms VALUES (?1, ?2, ?3, ?4)")?;
        for (id, title) in pairs(tx, &format!("{NAMED} EXCEPT {WAS_NAMED}"))? {
            for (normed, rank, form) in own(&id, title.as_deref()) {
                insert.execute((&normed, rank, &id, form))?;
                words_put(tx, &normed)?;
            }
        }
        for (id, alias) in pairs(tx, &format!("{ALIASED} EXCEPT {WAS_ALIASED}"))? {
            let alias = alias.unwrap_or_default();
            let normed = norm(&alias);
            insert.execute((&normed, ALIAS, &id, &alias))?;
            words_put(tx, &normed)?;
        }
    }
    words_drop(tx, &gone)?;
    tx.execute_batch("DROP TABLE temp.named_before; DROP TABLE temp.alias_before;")
}

#[cfg(test)]
mod tests;
