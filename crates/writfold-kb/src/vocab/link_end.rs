//! Which record a link's `from` names (#343, #1789, law R,
//! `Calculus.Instance.KB.endTold` and `fromTold`): its unclaimed ID first,
//! whatever another name says; else another name of exactly one record when
//! no unread file could change names; another name of two is ambiguous,
//! never a choice; text no record answers to is the node it says, as a
//! `code:` end is. [`writfold_core::vocab::link_end_told`] decides; this
//! asks the index (tested IO). It is the one reader the count
//! ([`super::counted`]) and `out:` and `in:` (`matching/eval.rs`) take a
//! link's `from` from, so they are never handed different ends.
use rusqlite::{Connection, OptionalExtension};
use std::collections::{BTreeMap, HashMap};
use writfold_core::guard::Fact;
use writfold_core::vocab::{End, link_end_told};
use writfold_records::layout::{IdClaim, Kind, claims_before};

/// A link's `from`, resolved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum From {
    /// The record it names.
    One(String),
    /// Another name of each of these records.
    Ambiguous(Vec<String>),
    /// Cannot be told: an unread record file could change what this names.
    Untold,
    /// No record answers to it: the text itself.
    Missing(String),
}

impl From {
    /// Whether the link is from `id` (`KB.fromTold`): met when it names
    /// `id`, unknown when it is untold or ambiguous and may be `id`, else
    /// unmet.
    pub fn is(&self, id: &str) -> Fact {
        match self {
            From::One(x) | From::Missing(x) if x == id => Fact::Met,
            From::Ambiguous(ids) if ids.iter().any(|x| x == id) => Fact::Unknown,
            From::Untold => Fact::Unknown,
            From::One(_) | From::Missing(_) | From::Ambiguous(_) => Fact::Unmet,
        }
    }

    /// The records the link may be from: the one it names, each of an
    /// ambiguity, or the text no record answers to.
    pub fn candidates(&self) -> Vec<String> {
        match self {
            From::One(x) | From::Missing(x) => vec![x.clone()],
            From::Ambiguous(ids) => ids.clone(),
            From::Untold => Vec::new(),
        }
    }
}

/// Unread files in the index that could claim a record ID or alias (#1789),
/// judged through the closed family table [`Kind::claims`].
struct Unread {
    files: Vec<(String, Kind)>,
    any_alias: bool,
}

impl Unread {
    fn load(conn: &Connection) -> rusqlite::Result<Self> {
        let mut st = conn.prepare_cached(
            "SELECT path, kind FROM files WHERE parse_status <> 'ok' ORDER BY path",
        )?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut files = Vec::new();
        let mut any_alias = false;
        for row in rows {
            let (path, raw) = row?;
            let kind = Kind::parse(&raw).unwrap_or(Kind::Asset);
            let claims = kind.claims();
            if claims.id != IdClaim::None || claims.alias {
                any_alias |= claims.alias;
                files.push((path, kind));
            }
        }
        Ok(Self { files, any_alias })
    }

    fn claimed(&self, text: &str, holder: Option<&str>) -> bool {
        self.files
            .iter()
            .any(|(path, kind)| kind.may_claim_id(path, text) && claims_before(path, holder))
    }

    fn aliases_whole(&self, alias_holders: &[(String, String)]) -> bool {
        !self.any_alias
            && !alias_holders
                .iter()
                .any(|(id, path)| self.claimed(id, Some(path)))
    }

    fn all_told(&self) -> bool {
        self.files.is_empty()
    }
}

fn resolve_with(conn: &Connection, unread: &Unread, text: &str) -> rusqlite::Result<From> {
    let holder: Option<String> = conn
        .prepare_cached("SELECT path FROM records WHERE id = ?1")?
        .query_row([text], |r| r.get(0))
        .optional()?;
    let claimed = unread.claimed(text, holder.as_deref());
    let named = conn
        .prepare_cached(
            "SELECT DISTINCT a.record_id, r.path FROM aliases a \
             JOIN records r ON r.id = a.record_id \
             WHERE a.alias = ?1 ORDER BY a.record_id",
        )?
        .query_map([text], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let whole = unread.aliases_whole(&named);
    Ok(
        match link_end_told(claimed, whole, holder.is_some(), named.len()) {
            End::Id => From::One(text.to_owned()),
            End::Name => named
                .into_iter()
                .next()
                .map_or_else(|| From::Missing(text.to_owned()), |(id, _)| From::One(id)),
            End::Ambiguous if claimed || !whole => From::Untold,
            End::Ambiguous => From::Ambiguous(named.into_iter().map(|(id, _)| id).collect()),
            End::Missing => From::Missing(text.to_owned()),
        },
    )
}

/// Resolve the text a link's `from` is written as.
pub fn resolve(conn: &Connection, text: &str) -> rusqlite::Result<From> {
    let unread = Unread::load(conn)?;
    resolve_with(conn, &unread, text)
}

/// [`resolve`] once per distinct text, reading the unread files once.
pub struct Names<'c> {
    conn: &'c Connection,
    unread: Option<Unread>,
    seen: HashMap<String, From>,
}

impl<'c> Names<'c> {
    pub fn new(conn: &'c Connection) -> Self {
        Names {
            conn,
            unread: None,
            seen: HashMap::new(),
        }
    }

    fn ensure_unread(&mut self) -> rusqlite::Result<()> {
        if self.unread.is_none() {
            self.unread = Some(Unread::load(self.conn)?);
        }
        Ok(())
    }

    fn all_told(&mut self) -> rusqlite::Result<bool> {
        self.ensure_unread()?;
        Ok(self.unread.as_ref().is_none_or(Unread::all_told))
    }

    pub fn of(&mut self, text: &str) -> rusqlite::Result<From> {
        if let Some(found) = self.seen.get(text) {
            return Ok(found.clone());
        }
        self.ensure_unread()?;
        let found = match &self.unread {
            Some(unread) => resolve_with(self.conn, unread, text)?,
            None => resolve_with(self.conn, &EMPTY_UNREAD, text)?,
        };
        self.seen.insert(text.to_owned(), found.clone());
        Ok(found)
    }
}

static EMPTY_UNREAD: Unread = Unread {
    files: Vec::new(),
    any_alias: false,
};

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
    let mut names = Names::new(conn);
    let whole = names.all_told()?;
    let map = |r: &rusqlite::Row<'_>| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, u32>(4)?,
        ))
    };
    let rows: Vec<(String, String, String, String, u32)> = match (out, whole) {
        (true, true) => {
            let sql = format!(
                "SELECT dst, src, status, prov_path, prov_line FROM edges WHERE {} AND rel = ?2 \
                 AND (?3 IS NULL OR dst = ?3) ORDER BY src, rel, dst, prov_path, prov_line",
                may_name("src", "?1")
            );
            conn.prepare_cached(&sql)?
                .query_map((id, rel, end), map)?
                .collect::<rusqlite::Result<_>>()?
        }
        (true, false) => conn
            .prepare_cached(
                "SELECT dst, src, status, prov_path, prov_line FROM edges \
                 WHERE rel = ?1 AND (?2 IS NULL OR dst = ?2) \
                 ORDER BY src, rel, dst, prov_path, prov_line",
            )?
            .query_map((rel, end), map)?
            .collect::<rusqlite::Result<_>>()?,
        (false, true) => {
            let sql = format!(
                "SELECT src, src, status, prov_path, prov_line FROM edges WHERE dst = ?1 AND rel = ?2 \
                 AND (?3 IS NULL OR {}) ORDER BY src, rel, dst, prov_path, prov_line",
                may_name("src", "?3")
            );
            conn.prepare_cached(&sql)?
                .query_map((id, rel, end), map)?
                .collect::<rusqlite::Result<_>>()?
        }
        (false, false) => conn
            .prepare_cached(
                "SELECT src, src, status, prov_path, prov_line FROM edges \
                 WHERE dst = ?1 AND rel = ?2 ORDER BY src, rel, dst, prov_path, prov_line",
            )?
            .query_map((id, rel), map)?
            .collect::<rusqlite::Result<_>>()?,
    };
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
        assert_eq!(
            (From::Untold.is("api"), From::Untold.is("db")),
            (Fact::Unknown, Fact::Unknown)
        );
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
            "CREATE TABLE files(path TEXT PRIMARY KEY, kind TEXT NOT NULL, parse_status TEXT NOT NULL);
             CREATE TABLE records(id TEXT PRIMARY KEY, path TEXT NOT NULL);
             CREATE TABLE aliases(alias TEXT, record_id TEXT, source TEXT);
             INSERT INTO records VALUES
               ('api', 'inventory/assets/a-api.json'),
               ('web', 'inventory/assets/m-web.json'),
               ('db', 'inventory/assets/z-db.json');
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
        // A broken relationship file only claims its own rel:<stem> ID and no aliases.
        conn.execute(
            "INSERT INTO files VALUES ('inventory/relationships/bad.json', 'relationship', 'err')",
            [],
        )?;
        assert_eq!(resolve(&conn, "api")?, From::One("api".into()));
        assert_eq!(resolve(&conn, "front")?, From::One("web".into()));
        assert_eq!(resolve(&conn, "ghost")?, From::Missing("ghost".into()));
        assert_eq!(resolve(&conn, "rel:bad")?, From::Untold);
        // A broken asset file at k-bad.json only claims its own path ID `k-bad`
        // (#1757), leaving `api` and `web` told, while making `k-bad`, aliases,
        // and missing names untold.
        conn.execute(
            "INSERT INTO files VALUES ('inventory/assets/k-bad.json', 'asset', 'err')",
            [],
        )?;
        assert_eq!(resolve(&conn, "api")?, From::One("api".into()));
        assert_eq!(resolve(&conn, "web")?, From::One("web".into()));
        assert_eq!(resolve(&conn, "k-bad")?, From::Untold);
        assert_eq!(resolve(&conn, "front")?, From::Untold);
        assert_eq!(resolve(&conn, "ghost")?, From::Untold);
        // `edges` works both when all files read and when an unread file is present.
        conn.execute_batch(
            "CREATE TABLE edges(src TEXT, rel TEXT, dst TEXT, status TEXT, prov_path TEXT, prov_line INTEGER);
             INSERT INTO edges VALUES ('front', 'uses', 'api', 'explicit', 'r.json', 1);",
        )?;
        assert_eq!(edges(&conn, "web", (true, "uses"), None)?.len(), 1);
        assert_eq!(edges(&conn, "api", (false, "uses"), Some("web"))?.len(), 1);
        Ok(())
    }
}
