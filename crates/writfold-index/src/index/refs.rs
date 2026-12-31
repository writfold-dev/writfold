//! The rows of `refs` for one file, written where they differ (#1247).
//!
//! A row keeps its rowid while its relation, token and citation number stay
//! the same. The index on `token` points to rowids, so it is written only for
//! rows that come or go; a row whose line or place in the file moved is
//! updated where it is.
use crate::model::Reference;
use rusqlite::Transaction;
use std::collections::{HashMap, VecDeque};

/// The relation, token and citation number of a row.
type Identity<'a> = (&'a str, &'a str, Option<u32>);

/// What a row holds besides its identity.
struct Stored<'a> {
    ord: usize,
    line: u32,
    src: &'a str,
    origin: &'a str,
    status: &'a str,
}

impl Stored<'_> {
    /// Whether the row is already `r` at `ord`.
    fn is(&self, ord: usize, r: &Reference) -> bool {
        self.ord == ord
            && self.line == r.line
            && self.src == r.src
            && self.origin == r.origin
            && self.status == r.status
    }
}

/// What makes the stored rows those of the file: the rows to delete, those
/// to change where they are (with whether their place moves) and the
/// references that have no row.
#[derive(Default)]
struct Changes<'a> {
    gone: Vec<i64>,
    moved: Vec<(i64, bool, usize, &'a Reference)>,
    new: Vec<(usize, &'a Reference)>,
}

/// The references not yet paired with a row, those of one identity in file
/// order. The queues stand apart from the map, so that an identity borrowed
/// from a row can be looked up in it.
#[derive(Default)]
struct Unpaired<'a> {
    of: HashMap<Identity<'a>, usize>,
    queues: Vec<VecDeque<usize>>,
}

impl<'a> Unpaired<'a> {
    /// Every reference from the `from`-th on.
    fn from(references: &'a [Reference], from: usize) -> Self {
        let mut out = Self::default();
        for (ord, r) in references.iter().enumerate().skip(from) {
            let identity = (r.rel.as_str(), r.token.as_str(), r.cite);
            let next = out.queues.len();
            let at = *out.of.entry(identity).or_insert(next);
            if at == next {
                out.queues.push(VecDeque::new());
            }
            if let Some(queue) = out.queues.get_mut(at) {
                queue.push_back(ord);
            }
        }
        out
    }
}

/// Compare the stored rows of `path`, in file order, with `references`. The
/// k-th row of an identity is paired with its k-th reference. Rows are read
/// where SQLite holds them: a file may give tens of thousands.
fn changes<'a>(
    tx: &Transaction<'_>,
    path: &str,
    references: &'a [Reference],
) -> rusqlite::Result<Changes<'a>> {
    let sql = "SELECT rowid, ord, line, src, origin, status, rel, token, cite_ord \
               FROM refs WHERE path = ?1 ORDER BY ord";
    let mut statement = tx.prepare_cached(sql)?;
    let mut rows = statement.query([path])?;
    let mut found = Changes::default();
    // The rows before the first that differs are each paired with the
    // reference in their place, so nothing is kept for them.
    let mut same = 0_usize;
    let mut unpaired: Option<Unpaired<'a>> = None;
    while let Some(row) = rows.next()? {
        let was = Stored {
            ord: row.get(1)?,
            line: row.get(2)?,
            src: row.get_ref(3)?.as_str()?,
            origin: row.get_ref(4)?.as_str()?,
            status: row.get_ref(5)?.as_str()?,
        };
        let identity = (
            row.get_ref(6)?.as_str()?,
            row.get_ref(7)?.as_str()?,
            row.get(8)?,
        );
        if unpaired.is_none()
            && let Some(r) = references.get(same)
            && identity == (r.rel.as_str(), r.token.as_str(), r.cite)
            && was.is(same, r)
        {
            same = same.saturating_add(1);
            continue;
        }
        let rest = unpaired.get_or_insert_with(|| Unpaired::from(references, same));
        let at = rest.of.get(&identity).copied();
        let ord = at.and_then(|at| rest.queues.get_mut(at)?.pop_front());
        match ord.and_then(|ord| Some((ord, references.get(ord)?))) {
            Some((ord, r)) if was.is(ord, r) => {}
            Some((ord, r)) => found.moved.push((row.get(0)?, was.ord != ord, ord, r)),
            None => found.gone.push(row.get(0)?),
        }
    }
    let new = match unpaired {
        Some(rest) => {
            let mut ords: Vec<usize> = rest.queues.into_iter().flatten().collect();
            ords.sort_unstable();
            ords
        }
        None => (same..references.len()).collect(),
    };
    found.new = (new.into_iter())
        .filter_map(|ord| Some((ord, references.get(ord)?)))
        .collect();
    Ok(found)
}

/// Insert the references of `path` into an empty `refs` table during a
/// fresh build (#945): skips reading existing rows and diffing.
pub fn insert_fresh(
    tx: &Transaction<'_>,
    path: &str,
    references: &[Reference],
) -> rusqlite::Result<()> {
    if references.is_empty() {
        return Ok(());
    }
    let mut insert =
        tx.prepare_cached("INSERT INTO refs VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)")?;
    for (ord, r) in references.iter().enumerate() {
        insert.execute((
            path, r.line, ord, &r.src, &r.rel, &r.token, r.origin, &r.status, r.cite,
        ))?;
    }
    Ok(())
}

/// Make the rows of `path` those of `references`, in their order.
pub fn replace(tx: &Transaction<'_>, path: &str, references: &[Reference]) -> rusqlite::Result<()> {
    let Changes { gone, moved, new } = changes(tx, path, references)?;
    let mut delete = tx.prepare_cached("DELETE FROM refs WHERE rowid = ?1")?;
    for row in gone {
        delete.execute([row])?;
    }
    // `(path, ord)` is a key: the rows that change place leave theirs for
    // numbers no row holds before any takes its new one.
    let mut aside = tx.prepare_cached("UPDATE refs SET ord = -1 - ord WHERE rowid = ?1")?;
    for (row, _, _, _) in moved.iter().filter(|(_, shifts, _, _)| *shifts) {
        aside.execute([row])?;
    }
    let mut update = tx.prepare_cached(
        "UPDATE refs SET ord = ?1, line = ?2, src = ?3, origin = ?4, status = ?5 \
         WHERE rowid = ?6",
    )?;
    for (row, _, ord, r) in &moved {
        update.execute((ord, r.line, &r.src, r.origin, &r.status, row))?;
    }
    let mut insert =
        tx.prepare_cached("INSERT INTO refs VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)")?;
    for (ord, r) in new {
        insert.execute((
            path, r.line, ord, &r.src, &r.rel, &r.token, r.origin, &r.status, r.cite,
        ))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
