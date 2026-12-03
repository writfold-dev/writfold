//! The relationship records a count reads (#284), each under the record
//! its `from` names as [`super::link_end`] resolves it (#343), the one
//! reader `out:` and `in:` take a link's `from` from; an ambiguous
//! `from` is kept apart, under each record it may name. Tested IO.
use super::link_end::{self, From, Names};
use rusqlite::Connection;
use std::collections::HashMap;

/// One relationship record, as the index holds it.
#[derive(Clone)]
pub struct Link {
    pub status: String,
    /// The record's file, as the index holds it.
    pub path: String,
    /// The target the index resolved the link to; `None` when it did not.
    pub to: Option<String>,
}

/// The relationship records of a KB (or of one subject), by `(from, type)`.
pub struct Ends {
    /// Every relationship file parsed.
    pub(super) whole: bool,
    by: HashMap<(String, String), Vec<Link>>,
    /// The links whose `from` is ambiguous, under each record it may be.
    maybe: HashMap<(String, String), Vec<Link>>,
}

impl Ends {
    /// The relationship records of `subject`, or of every record.
    pub fn load(conn: &Connection, subject: Option<&str>) -> Self {
        let bad = "SELECT COUNT(*) FROM files WHERE parse_status <> 'ok' \
                   AND path GLOB 'inventory/relationships/*'";
        let bad: rusqlite::Result<i64> = conn.query_row(bad, [], |r| r.get(0));
        let mut ends = Ends {
            whole: bad.is_ok_and(|n| n == 0),
            by: HashMap::new(),
            maybe: HashMap::new(),
        };
        // A query that failed is an index that cannot be told: not whole.
        ends.whole &= ends.read(conn, subject).is_ok();
        ends
    }

    fn read(&mut self, conn: &Connection, subject: Option<&str>) -> rusqlite::Result<()> {
        // A link's `from` may be another name: it counts for the record
        // [`link_end`] resolves it to (law R), as `out:` reads it.
        let sql = format!(
            "SELECT f, ty, status, dst, path FROM (SELECT json_extract(r.extra, '$.from') AS f, \
            json_extract(r.extra, '$.type') AS ty, r.status AS status, r.path AS path, \
            (SELECT dst FROM edges e WHERE e.prov_path = r.path AND e.origin = 'authored' LIMIT 1) \
            AS dst FROM records r WHERE r.kind = 'relationship' \
            AND r.path GLOB 'inventory/relationships/*') WHERE ?1 IS NULL OR {}",
            link_end::may_name("f", "?1")
        );
        let mut st = conn.prepare_cached(&sql)?;
        let rows = st.query_map([subject], |r| {
            let key = (r.get::<_, String>(0)?, r.get::<_, String>(1)?);
            let status: Option<String> = r.get(2)?;
            let to: Option<String> = r.get(3)?;
            Ok((key, status.unwrap_or_default(), to, r.get::<_, String>(4)?))
        })?;
        let mut names = Names::new(conn);
        for row in rows {
            let ((from, ty), status, to, path) = row?;
            let link = Link { status, path, to };
            let (into, ids) = match names.of(&from)? {
                From::One(id) => (&mut self.by, vec![id]),
                From::Ambiguous(ids) => (&mut self.maybe, ids),
                From::Missing(_) => continue,
            };
            for id in ids.into_iter().filter(|id| subject.is_none_or(|s| s == id)) {
                into.entry((id, ty.clone())).or_default().push(link.clone());
            }
        }
        Ok(())
    }

    pub(super) fn of(&self, subject: &str, ty: &str) -> &[Link] {
        let key = (subject.to_owned(), ty.to_owned());
        self.by.get(&key).map_or(&[], Vec::as_slice)
    }

    /// The links of type `ty` whose `from` is ambiguous and may be `subject`.
    pub(super) fn maybe_of(&self, subject: &str, ty: &str) -> &[Link] {
        let key = (subject.to_owned(), ty.to_owned());
        self.maybe.get(&key).map_or(&[], Vec::as_slice)
    }
}
