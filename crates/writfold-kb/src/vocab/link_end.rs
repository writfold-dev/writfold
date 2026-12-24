//! Which record a link's `from` names (#343, law R,
//! `Calculus.Instance.KB.endOf` and `fromIs`): its ID first, whatever
//! another name says; else another name of exactly one record; another
//! name of two is ambiguous, never a choice; text no record answers to is
//! the node it says, as a `code:` end is. [`writfold_core::vocab::link_end`]
//! decides; this asks the index (tested IO). It is the one reader the count
//! ([`super::counted`]) and `out:` and `in:` (`matching/eval.rs`) take a
//! link's `from` from, so they are never handed different ends.
use rusqlite::Connection;
use std::collections::{BTreeMap, HashMap};
use writfold_core::guard::Fact;
use writfold_core::vocab::{End, link_end};

/// A link's `from`, resolved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum From {
    /// The record it names.
    One(String),
    /// Another name of each of these records.
    Ambiguous(Vec<String>),
    /// No record answers to it: the text itself.
    Missing(String),
}

impl From {
    /// Whether the link is from `id` (`KB.fromIs`): met when it names
    /// `id`, unknown when it is ambiguous and may be `id`, else unmet.
    pub fn is(&self, id: &str) -> Fact {
        match self {
            From::One(x) | From::Missing(x) if x == id => Fact::Met,
            From::Ambiguous(ids) if ids.iter().any(|x| x == id) => Fact::Unknown,
            From::One(_) | From::Missing(_) | From::Ambiguous(_) => Fact::Unmet,
        }
    }

    /// The records the link may be from: the one it names, each of an
    /// ambiguity, or the text no record answers to.
    pub fn candidates(&self) -> Vec<String> {
        match self {
            From::One(x) | From::Missing(x) => vec![x.clone()],
            From::Ambiguous(ids) => ids.clone(),
        }
    }
}

/// Resolve the text a link's `from` is written as.
pub fn resolve(conn: &Connection, text: &str) -> rusqlite::Result<From> {
    let id: bool = conn
        .prepare_cached("SELECT EXISTS (SELECT 1 FROM records WHERE id = ?1)")?
        .query_row([text], |r| r.get(0))?;
    let named = conn
        .prepare_cached(
            "SELECT DISTINCT record_id FROM aliases WHERE alias = ?1 ORDER BY record_id",
        )?
        .query_map([text], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(match link_end(id, named.len()) {
        End::Id => From::One(text.to_owned()),
        End::Name => named
            .into_iter()
            .next()
            .map_or_else(|| From::Missing(text.to_owned()), From::One),
        End::Ambiguous => From::Ambiguous(named),
        End::Missing => From::Missing(text.to_owned()),
    })
}

/// [`resolve`] once per distinct text.
pub struct Names<'c> {
    conn: &'c Connection,
    seen: HashMap<String, From>,
}

impl<'c> Names<'c> {
    pub fn new(conn: &'c Connection) -> Self {
        Names {
            conn,
            seen: HashMap::new(),
        }
    }

    pub fn of(&mut self, text: &str) -> rusqlite::Result<From> {
        if let Some(found) = self.seen.get(text) {
            return Ok(found.clone());
        }
        let found = resolve(self.conn, text)?;
        self.seen.insert(text.to_owned(), found.clone());
        Ok(found)
    }
}

/// The texts a link's `from` may be written as and still name `?1`: its ID
/// or another name of it (SQL over a column `{col}`).
pub fn may_name(col: &str, param: &str) -> String {
    format!("({col} = {param} OR {col} IN (SELECT alias FROM aliases WHERE record_id = {param}))")
}

/// An edge of one relation from or to a record: the other end, the
/// status, the file and line of the record that made it, and whether its
/// `from` is the one asked about.
pub struct Edge {
    pub other: String,
    pub status: String,
    pub path: String,
    pub line: u32,
    pub from: Fact,
}

/// The edges of `rel` from (`out`) or to the record `id`, narrowed to an
/// end when one is named. For `out:` each says whether its `from` is `id`;
/// for `in:R=S`, whether it is `S`; for `in:R`, any `from` is.
pub fn edges(
    conn: &Connection,
    id: &str,
    (out, rel): (bool, &str),
    end: Option<&str>,
) -> rusqlite::Result<Vec<Edge>> {
    let sql = match out {
        true => format!(
            "SELECT dst, src, status, prov_path, prov_line FROM edges WHERE {} AND rel = ?2 \
             AND (?3 IS NULL OR dst = ?3) ORDER BY src, rel, dst, prov_path, prov_line",
            may_name("src", "?1")
        ),
        false => format!(
            "SELECT src, src, status, prov_path, prov_line FROM edges WHERE dst = ?1 AND rel = ?2 \
             AND (?3 IS NULL OR {}) ORDER BY src, rel, dst, prov_path, prov_line",
            may_name("src", "?3")
        ),
    };
    let rows = conn
        .prepare_cached(&sql)?
        .query_map((id, rel, end), |r| {
            Ok((
                r.get(0)?,
                r.get::<_, String>(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<(String, String, String, String, u32)>>>()?;
    let mut names = Names::new(conn);
    let mut out_edges = Vec::new();
    for (other, src, status, path, line) in rows {
        let from = match (out, end) {
            (true, _) => names.of(&src)?.is(id),
            (false, Some(s)) => names.of(&src)?.is(s),
            (false, None) => Fact::Met,
        };
        out_edges.push(Edge {
            other,
            status,
            path,
            line,
            from,
        });
    }
    Ok(out_edges)
}

/// The statuses of the authored links no edge resolved, by `(record,
/// relation)` for each record their `from` may be: a link out that exists
/// and whose end is not a record here.
pub fn unresolved(conn: &Connection) -> rusqlite::Result<BTreeMap<(String, String), Vec<String>>> {
    let rows = conn
        .prepare_cached(
            "SELECT r.src, r.rel, r.status FROM refs r WHERE r.origin = 'authored' AND NOT EXISTS \
             (SELECT 1 FROM edges e WHERE e.src = r.src AND e.rel = r.rel \
              AND e.prov_path = r.path AND e.prov_line = r.line) \
             ORDER BY r.path, r.ord",
        )?
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<Vec<(String, String, String)>>>()?;
    let mut names = Names::new(conn);
    let mut out: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for (src, rel, status) in rows {
        for id in names.of(&src)?.candidates() {
            out.entry((id, rel.clone()))
                .or_default()
                .push(status.clone());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_from_is_its_record_or_a_doubt() {
        let one = From::One("api".into());
        assert_eq!((one.is("api"), one.is("web")), (Fact::Met, Fact::Unmet));
        let two = From::Ambiguous(vec!["api".into(), "web".into()]);
        assert_eq!((two.is("api"), two.is("db")), (Fact::Unknown, Fact::Unmet));
        let none = From::Missing("code:x".into());
        assert_eq!(
            (none.is("code:x"), none.is("api")),
            (Fact::Met, Fact::Unmet)
        );
    }

    #[test]
    fn the_index_resolves_an_id_first() -> rusqlite::Result<()> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch(
            "CREATE TABLE records(id TEXT PRIMARY KEY);
             CREATE TABLE aliases(alias TEXT, record_id TEXT, source TEXT);
             INSERT INTO records VALUES ('api'), ('web'), ('db');
             INSERT INTO aliases VALUES ('front', 'web', 'alias'), ('api', 'db', 'alias'),
               ('svc', 'api', 'alias'), ('svc', 'web', 'alias'), ('one', 'db', 'alias'),
               ('one', 'db', 'locator');",
        )?;
        assert_eq!(resolve(&conn, "api")?, From::One("api".into()));
        assert_eq!(resolve(&conn, "front")?, From::One("web".into()));
        assert_eq!(resolve(&conn, "one")?, From::One("db".into()));
        let both = From::Ambiguous(vec!["api".into(), "web".into()]);
        assert_eq!(resolve(&conn, "svc")?, both);
        assert_eq!(resolve(&conn, "ghost")?, From::Missing("ghost".into()));
        Ok(())
    }
}
