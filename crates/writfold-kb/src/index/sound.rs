//! Whether a copied index is sound (#1357): every page as SQLite's
//! `quick_check` reads it, and every index of SQLite holding just what its
//! table holds, in order.
//!
//! The two together are what `integrity_check` asks. It looks up each row
//! of a table in each of its indexes, so on an index larger than the page
//! cache it reads a page for nearly every row: three million reads and
//! most of the first command's ten seconds, on a KB of 9,872 files. Here
//! the table and the index are each read once, from end to end, and
//! compared by a sum over their rows.
use super::open::connect;
use crate::error::Result;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, Row};
use std::cmp::Ordering;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

/// One index of SQLite beside its table.
struct Index {
    table: String,
    name: String,
    /// The columns the index holds, its own first, then the row's key.
    columns: Vec<String>,
    /// How many of them are its own, when no two rows may share them.
    unique: Option<usize>,
}

/// Whether SQLite finds nothing wrong in the file, on connections of its
/// own: the two halves only read, so they run beside each other.
pub fn sound(file: &Path) -> Result<bool> {
    let (pages, indexes) = std::thread::scope(|scope| {
        let indexes = scope.spawn(|| indexes(file));
        let pages = pages(file);
        (pages, indexes.join())
    });
    // Damaged pages can fail the reading of an index too: they speak first.
    Ok(pages? && indexes.unwrap_or_else(|panic| std::panic::resume_unwind(panic))?)
}

fn pages(file: &Path) -> Result<bool> {
    said_ok(&connect(file)?, "PRAGMA quick_check(1)")
}

fn said_ok(conn: &Connection, check: &str) -> Result<bool> {
    let said: String = conn.query_row(check, [], |r| r.get(0))?;
    Ok(said == "ok")
}

fn indexes(file: &Path) -> Result<bool> {
    let conn = connect(file)?;
    let Some(indexes) = listed(&conn)? else {
        // An index this does not know how to read: SQLite does.
        return said_ok(&conn, "PRAGMA integrity_check(1)");
    };
    for index in &indexes {
        if !agrees(&conn, index)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Every index of SQLite that is a tree beside its table's; `None` when
/// one is partial, over an expression, descending or not ordered by bytes.
fn listed(conn: &Connection) -> Result<Option<Vec<Index>>> {
    let mut tables = conn.prepare(
        "SELECT name, wr FROM pragma_table_list
         WHERE schema = 'main' AND type IN ('table', 'shadow') ORDER BY name",
    )?;
    let tables = tables
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut list = conn.prepare(
        "SELECT name, \"unique\", origin, partial FROM pragma_index_list(?1) ORDER BY name",
    )?;
    let mut parts = conn.prepare(
        "SELECT cid, name, \"desc\", coll, \"key\" FROM pragma_index_xinfo(?1) ORDER BY seqno",
    )?;
    let mut found = Vec::new();
    for (table, without_rowid) in tables {
        let of_table = list
            .query_map([&table], |r| {
                let name: String = r.get(0)?;
                let unique: bool = r.get(1)?;
                let origin: String = r.get(2)?;
                Ok((name, unique, origin, r.get::<_, bool>(3)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (name, unique, origin, partial) in of_table {
            // The primary key of a table without row IDs is the table.
            if without_rowid && origin == "pk" {
                continue;
            }
            if partial {
                return Ok(None);
            }
            let mut columns = Vec::new();
            let mut own = 0;
            let mut rows = parts.query([&name])?;
            while let Some(row) = rows.next()? {
                let cid: i64 = row.get(0)?;
                let descending: bool = row.get(2)?;
                let order: Option<String> = row.get(3)?;
                if cid < -1 || descending || order.is_some_and(|by| by != "BINARY") {
                    return Ok(None);
                }
                own += usize::from(row.get::<_, bool>(4)?);
                columns.push(match cid {
                    -1 => "rowid".to_owned(),
                    _ => quoted(&row.get::<_, String>(1)?),
                });
            }
            found.push(Index {
                table: table.clone(),
                name,
                columns,
                unique: unique.then_some(own),
            });
        }
    }
    Ok(Some(found))
}

/// A value as SQLite orders it, owned.
#[derive(PartialEq, Hash)]
enum Held {
    Null,
    Integer(i64),
    Real(u64),
    Text(Vec<u8>),
    Blob(Vec<u8>),
}

impl Held {
    fn set(&mut self, value: ValueRef<'_>) {
        match (self, value) {
            (Held::Text(held), ValueRef::Text(bytes))
            | (Held::Blob(held), ValueRef::Blob(bytes)) => {
                held.clear();
                held.extend_from_slice(bytes);
            }
            (held, value) => {
                *held = match value {
                    ValueRef::Null => Held::Null,
                    ValueRef::Integer(n) => Held::Integer(n),
                    ValueRef::Real(n) => Held::Real(n.to_bits()),
                    ValueRef::Text(bytes) => Held::Text(bytes.to_vec()),
                    ValueRef::Blob(bytes) => Held::Blob(bytes.to_vec()),
                };
            }
        }
    }

    fn order(&self, other: &Held) -> Ordering {
        let class = |held: &Held| match held {
            Held::Null => 0,
            Held::Integer(_) | Held::Real(_) => 1,
            Held::Text(_) => 2,
            Held::Blob(_) => 3,
        };
        match (self, other) {
            (Held::Integer(a), Held::Integer(b)) => a.cmp(b),
            (Held::Real(a), Held::Real(b)) => f64::from_bits(*a).total_cmp(&f64::from_bits(*b)),
            (Held::Text(a), Held::Text(b)) | (Held::Blob(a), Held::Blob(b)) => a.cmp(b),
            _ => class(self).cmp(&class(other)),
        }
    }
}

/// How many rows were read, and the sum of a hash of each.
#[derive(Default, PartialEq)]
struct Sum {
    rows: u64,
    hashes: u64,
}

impl Sum {
    fn add(&mut self, row: &[Held]) {
        let mut hasher = DefaultHasher::new();
        row.hash(&mut hasher);
        self.rows = self.rows.wrapping_add(1);
        self.hashes = self.hashes.wrapping_add(hasher.finish());
    }
}

fn read_into(held: &mut [Held], row: &Row<'_>) -> rusqlite::Result<()> {
    for (at, cell) in held.iter_mut().enumerate() {
        cell.set(row.get_ref(at)?);
    }
    Ok(())
}

/// The sum of the rows of `sql`; `None` when `each` refuses one.
fn summed(
    conn: &Connection,
    sql: &str,
    width: usize,
    mut each: impl FnMut(&[Held]) -> bool,
) -> Result<Option<Sum>> {
    let mut statement = conn.prepare(sql)?;
    let mut rows = statement.query([])?;
    let mut held: Vec<Held> = std::iter::repeat_with(|| Held::Null).take(width).collect();
    let mut sum = Sum::default();
    while let Some(row) = rows.next()? {
        read_into(&mut held, row)?;
        if !each(&held) {
            return Ok(None);
        }
        sum.add(&held);
    }
    Ok(Some(sum))
}

/// Whether the index holds a row for each row of its table and no other,
/// its entries in order, and no two alike where it says so.
fn agrees(conn: &Connection, index: &Index) -> Result<bool> {
    let columns = index.columns.join(", ");
    let (table, name) = (quoted(&index.table), quoted(&index.name));
    let width = index.columns.len();
    let of_table = format!("SELECT {columns} FROM {table} NOT INDEXED");
    let of_index = format!("SELECT {columns} FROM {table} INDEXED BY {name}");
    let mut last: Vec<Held> = std::iter::repeat_with(|| Held::Null).take(width).collect();
    let mut first = true;
    let in_index = summed(conn, &of_index, width, |row| {
        let differs = |(a, b): (&Held, &Held)| Some(a.order(b)).filter(|o| o.is_ne());
        let order = last.iter().zip(row).find_map(differs);
        let at = last.iter().zip(row).position(|(a, b)| a.order(b).is_ne());
        let alike = index.unique.is_some_and(|own| {
            at.is_none_or(|at| at >= own) && !row.iter().take(own).any(|v| *v == Held::Null)
        });
        let ordered = first || (order.is_some_and(Ordering::is_lt) && !alike);
        first = false;
        for (held, value) in last.iter_mut().zip(row) {
            match value {
                Held::Null => *held = Held::Null,
                Held::Integer(n) => *held = Held::Integer(*n),
                Held::Real(n) => *held = Held::Real(*n),
                Held::Text(b) => held.set(ValueRef::Text(b)),
                Held::Blob(b) => held.set(ValueRef::Blob(b)),
            }
        }
        ordered
    })?;
    let Some(in_index) = in_index else {
        return Ok(false);
    };
    Ok(summed(conn, &of_table, width, |_| true)? == Some(in_index))
}

#[cfg(test)]
mod tests;
