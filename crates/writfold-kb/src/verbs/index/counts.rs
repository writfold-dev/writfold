//! What the `count:` lines of `index status` count.
use crate::error::Result;
use rusqlite::Connection;

/// The edges that are authored or derived, and the mentions, in one pass.
pub(super) const EDGES: &str = "SELECT COUNT(*) FILTER (WHERE origin <> 'mention'), \
                     COUNT(*) FILTER (WHERE origin = 'mention') FROM edges";

/// References that no edge came of, read from the index that holds what
/// is compared (#1259). A candidate that names nothing is no reference.
pub(super) const UNRESOLVED: &str = "SELECT COUNT(*) FROM refs INDEXED BY refs_authored \
    WHERE NOT EXISTS (SELECT 1 FROM edges e \
    WHERE e.prov_path = refs.path AND e.prov_line = refs.line AND e.src = refs.src \
    AND e.rel = refs.rel)";

pub(super) fn counted(index: &Connection) -> Result<[(&'static str, usize); 6]> {
    let one = |sql: &str| index.query_row(sql, [], |r| r.get::<_, usize>(0));
    let (edges, mentions) = index.query_row(EDGES, [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok([
        ("files", one("SELECT COUNT(*) FROM files")?),
        (
            "citations",
            one("SELECT COUNT(*) FROM citations WHERE illustrative = 0")?,
        ),
        ("edges", edges),
        ("mentions", mentions),
        ("unresolved", one(UNRESOLVED)?),
        ("cached-verdicts", one("SELECT COUNT(*) FROM cite_checks")?),
    ])
}
