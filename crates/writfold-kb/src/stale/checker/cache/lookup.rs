//! Seek this occurrence first. Only the fallback is shared: even a miss
//! can visit every copy of a token when no matching checker answered it.
use super::{Cite, Row};
use rusqlite::{Connection, OptionalExtension, Result, TransactionState};
use std::cell::RefCell;
use std::collections::BTreeMap;

// A scalar subquery yields a row even on a miss. Keep that reader open
// through fallback and decoding so the rowid belongs to the same snapshot.
const EXACT: &str = "SELECT (SELECT k.rowid FROM cite_checks k JOIN citations c USING(path, ord)
    WHERE c.raw = ?1 AND (k.repo_head = ?2 OR k.repo_head GLOB ?2 || '@*')
      AND k.path = ?3 AND k.ord = ?4)";
// Keep the ordered raw-token range on the outside of the join.
const FALLBACK: &str = "SELECT k.rowid FROM citations c CROSS JOIN cite_checks k USING(path, ord)
    WHERE c.raw = ?1 AND (k.repo_head = ?2 OR k.repo_head GLOB ?2 || '@*')
    ORDER BY c.path, c.ord LIMIT 1";
const VERDICT: &str = "SELECT verdict, new_first, new_last, new_path, repo_head, detail, checked_at
    FROM cite_checks WHERE rowid = ?1";

/// One reader's fallback positions, not verdicts. Local writes advance
/// total_changes; commits from other connections advance data_version.
#[derive(Default)]
pub(crate) struct Lookup(RefCell<Fallbacks>);

#[derive(Default)]
struct Fallbacks {
    snapshot: Option<(usize, u64, i64)>,
    positions: BTreeMap<(String, String), Option<i64>>,
}

impl Lookup {
    fn fallback(&self, conn: &Connection, raw: &str, head: &str) -> Result<Option<i64>> {
        let first = || {
            conn.prepare_cached(FALLBACK)?
                .query_row((raw, head), |r| r.get(0))
                .optional()
        };
        // Never memoize uncommitted rows: a rollback need not advance either counter.
        if conn.transaction_state(Some("main"))? == TransactionState::Write {
            return first();
        }
        let version = conn
            .prepare_cached("PRAGMA main.data_version")?
            .query_row([], |r| r.get(0))?;
        let snapshot = Some((
            std::ptr::from_ref(conn).addr(),
            conn.total_changes(),
            version,
        ));
        let mut memo = self.0.borrow_mut();
        if memo.snapshot != snapshot {
            memo.positions.clear();
            memo.snapshot = snapshot;
        }
        let key = (raw.to_owned(), head.to_owned());
        if let Some(position) = memo.positions.get(&key) {
            return Ok(*position);
        }
        let position = first()?;
        memo.positions.insert(key, position);
        Ok(position)
    }

    pub(super) fn row(&self, conn: &Connection, name: &str, cite: &Cite) -> Result<Option<Row>> {
        let head = format!("checker:{name}");
        conn.prepare_cached(EXACT)?
            .query_row((&cite.raw, &head, &cite.path, cite.ord), |r| {
                let id = match r.get::<_, Option<i64>>(0)? {
                    Some(id) => Some(id),
                    None => self.fallback(conn, &cite.raw, &head)?,
                };
                let Some(id) = id else { return Ok(None) };
                conn.prepare_cached(VERDICT)?.query_row([id], |r| {
                    Ok(Some(Row {
                        said: r.get(0)?,
                        first: r.get(1)?,
                        last: r.get(2)?,
                        path: r.get(3)?,
                        head: r.get(4)?,
                        detail: r.get(5)?,
                        checked_at: r.get(6)?,
                    }))
                })
            })
    }
}

#[cfg(test)]
#[path = "lookup_tests.rs"]
mod tests;
