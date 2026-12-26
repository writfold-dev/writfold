//! What a reader that runs no check shows for a citation (#35): the same
//! verdict the gates use. For a checked kind, the newest of this machine's
//! cached answer and the committed check receipts, aged against the kind's
//! `max_age` ([`super::checker::cache::pick`], through the proved
//! `verdict::recorded::newest` and `verdict::aged`). For a pinned citation
//! into a store that declares `recorded_max_age`, a recorded verdict when
//! this machine's own is missing or `unverifiable`
//! ([`super::pin_receipt::stand_in`], proved in `Store.lean`). Every other
//! citation reads its cached row as before. It reads the KB's own receipt
//! files and the index, once per answer; it starts no checker, spawns no
//! Git, fetches nothing and writes nothing. Tested.
use super::checker::cache;
use super::checker::receipt::Receipts;
use super::kinds::Kinds;
use super::{Checked, Cite, Verdict, pin_receipt};
use crate::error::Result;
use crate::store::Stores;
use rusqlite::{Connection, OptionalExtension};
use std::path::{Path, PathBuf};

/// A verdict as readers show it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Shown {
    pub verdict: String,
    pub head: Option<String>,
    pub moved: (Option<u32>, Option<u32>, Option<String>),
    /// Set when read from a committed receipt, not this machine's own
    /// check: which receipt, and when it was checked.
    pub recorded: Option<super::Recorded>,
}

/// The declarations and receipts one answer reads, loaded once.
pub struct View {
    root: PathBuf,
    kinds: Kinds,
    receipts: Receipts,
    lookup: cache::Lookup,
    stores: Stores,
    /// Declarations that could not be read (#68): a reader then says so
    /// and is partial, instead of showing committed verdicts as never
    /// checked.
    pub faults: Vec<String>,
}

/// Why a declaration could not be read, in one line.
fn fault(what: &str, error: &crate::error::KbError) -> String {
    let why = match error {
        crate::error::KbError::Definition(report) => crate::defs::why(report),
        other => other.to_string(),
    };
    format!("{what} could not be read ({why}); verdicts it governs are shown as unchecked")
}

impl View {
    pub fn load(root: &Path) -> Self {
        let mut faults = Vec::new();
        let kinds = super::kinds::read(root).unwrap_or_else(|e| {
            faults.push(fault("a source kind declaration (.writfold/sources/)", &e));
            Kinds::default()
        });
        let stores = crate::store::read(root).unwrap_or_else(|e| {
            faults.push(fault("a store declaration", &e));
            Stores::default()
        });
        let checked: Vec<String> = (kinds.iter())
            .filter(|k| kinds.checker(&k.name).is_some())
            .map(|k| k.name.clone())
            .collect();
        let receipts = Receipts::load(root, &kinds, checked.iter().map(String::as_str));
        View {
            root: root.to_path_buf(),
            kinds,
            receipts,
            lookup: cache::Lookup::default(),
            stores,
            faults,
        }
    }

    /// What a reader shows for `cite` at `now`; `None` when nothing has
    /// observed it.
    pub fn shown(&self, conn: &Connection, now: i64, cite: &Cite) -> Result<Option<Shown>> {
        if let Some(kind) = cite
            .kind
            .as_deref()
            .filter(|k| self.kinds.checker(k).is_some())
        {
            let picked = cache::pick(
                &self.lookup,
                (conn, now),
                &self.kinds,
                kind,
                cite,
                &self.receipts,
            )?;
            return Ok(picked.as_ref().map(from_checked));
        }
        let cached = cached(conn, cite)?;
        let Some(store) = cite.repo.as_deref().and_then(|r| self.stores.get(r)) else {
            return Ok(cached);
        };
        if store.recorded_max_age.is_none()
            || cached.as_ref().is_some_and(|c| c.verdict != "unverifiable")
        {
            return Ok(cached);
        }
        let local = Checked {
            verdict: Verdict::Unverifiable("not-checked".into()),
            head: "none".into(),
            recorded: None,
        };
        let stood = pin_receipt::stand_in(&self.root, store, cite, local, now);
        Ok(match stood.recorded {
            Some(_) => Some(from_checked(&stood)),
            None => cached,
        })
    }
}

fn from_checked(checked: &Checked) -> Shown {
    let moved = match &checked.verdict {
        Verdict::Moved { path, first, last } => (Some(*first), Some(*last), path.clone()),
        Verdict::Renamed { to } => (None, None, Some(to.clone())),
        _ => (None, None, None),
    };
    Shown {
        verdict: checked.verdict.name().to_owned(),
        head: Some(checked.head.clone()),
        moved,
        recorded: checked.recorded.clone(),
    }
}

/// This machine's cached row for the citation, as `kb stale` wrote it.
fn cached(conn: &Connection, cite: &Cite) -> Result<Option<Shown>> {
    let row = conn
        .prepare_cached(
            "SELECT verdict, repo_head, new_first, new_last, new_path FROM cite_checks \
             WHERE path = ?1 AND ord = ?2",
        )?
        .query_row((&cite.path, cite.ord), |r| {
            Ok(Shown {
                verdict: r.get(0)?,
                head: r.get(1)?,
                moved: (r.get(2)?, r.get(3)?, r.get(4)?),
                recorded: None,
            })
        })
        .optional()?;
    Ok(row)
}

/// The citations of `path` the readers show (not illustrative), in order.
pub fn cites(conn: &Connection, path: &str) -> Result<Vec<Cite>> {
    let sql = format!(
        "SELECT {} FROM citations WHERE path = ?1 AND illustrative = 0 ORDER BY ord",
        crate::stale::cites::CITE_COLUMNS
    );
    let found = conn
        .prepare_cached(&sql)?
        .query_map([path], crate::stale::cites::read_cite)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(found)
}

/// Visit non-illustrative occurrences in a raw prefix, charging even the
/// illustrative rows. The one row beyond the prefix is never decoded.
pub(crate) fn visit_prefix(
    conn: &Connection,
    path: &str,
    room: &mut usize,
    mut take: impl FnMut(Cite),
) -> rusqlite::Result<bool> {
    let limit = i64::try_from(room.saturating_add(1)).unwrap_or(i64::MAX);
    let mut statement = conn.prepare_cached(&prefix_sql())?;
    let mut rows = statement.query((path, limit))?;
    while let Some(row) = rows.next()? {
        if *room == 0 {
            return Ok(true);
        }
        *room = room.saturating_sub(1);
        if !row.get::<_, bool>("illustrative")? {
            take(crate::stale::cites::read_cite(row)?);
        }
    }
    Ok(false)
}

fn prefix_sql() -> String {
    format!(
        "SELECT {}, illustrative FROM citations WHERE path = ?1 ORDER BY ord LIMIT ?2",
        crate::stale::cites::CITE_COLUMNS
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_seeks_by_path_and_charges_raw_rows_without_decoding_lookahead() -> Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(&crate::index::schema::ddl(true))?;
        let plan = format!("EXPLAIN QUERY PLAN {}", prefix_sql());
        let steps = db
            .prepare(&plan)?
            .query_map(("a", 3), |r| r.get::<_, String>(3))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(steps.len(), 1, "{steps:?}");
        assert!(
            steps
                .iter()
                .any(|s| s.contains("SEARCH citations USING INDEX") && s.contains("(path=?)")),
            "{steps:?}"
        );
        db.execute_batch(
            "INSERT INTO citations(path,ord,line,illustrative,complete,fields,raw) VALUES
            ('a',2,'bad line',0,1,'',''),('a',1,22,0,1,'',''),('a',0,1,1,1,'',''),('b',0,33,0,1,'','');",
        )?;
        let mut room = 2;
        let mut seen = Vec::new();
        assert!(visit_prefix(&db, "a", &mut room, |c| seen.push(c.line))?);
        assert_eq!((room, seen), (0, vec![22]));
        assert!(visit_prefix(&db, "b", &mut room, |_| {})?);
        assert!(!visit_prefix(&db, "c", &mut room, |_| {})?);
        let mut budget = 4;
        assert!(visit_prefix(&db, "a", &mut budget, |_| {}).is_err());
        assert_eq!(budget, 1);
        assert!(!visit_prefix(&db, "b", &mut budget, |_| {})?);
        Ok(())
    }
}
