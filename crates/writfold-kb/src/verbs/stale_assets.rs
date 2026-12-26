//! The assets `stale` reports: past their lifetime, or with a
//! `verified_at` or `ttl` that cannot be read (#942).
use crate::emit::Row;
use crate::error::Result;
use crate::index::query;
use crate::session::Session;
use crate::time::Aged;
use crate::vocab::row::{aged, record_row};

pub(super) struct Assets {
    pub rows: Vec<Row>,
    pub past: usize,
    pub unverifiable: usize,
}

/// The rows of the assets in `scope`, each counted once.
pub(super) fn report(session: &Session<'_>, scope: Option<&str>) -> Result<Assets> {
    let assets = query::records(&session.conn, "kind = 'asset' ORDER BY id", &[])?;
    let project = scope.filter(|s| !s.contains('/'));
    let mut found = Assets {
        rows: Vec::new(),
        past: 0,
        unverifiable: 0,
    };
    for rec in assets
        .iter()
        .filter(|rec| project.is_none_or(|p| rec.list("projects").iter().any(|q| q == p)))
    {
        let text = match aged(rec, session.now) {
            Aged::Past => {
                found.past += 1;
                format!(
                    "verified_at {} ttl {}",
                    rec.said("verified_at").unwrap_or_default(),
                    rec.said("ttl").unwrap_or_default()
                )
            }
            Aged::Unverifiable(why) => {
                found.unverifiable += 1;
                why
            }
            Aged::Fresh | Aged::NotJudged => continue,
        };
        let mut row = record_row(session, rec);
        row.text = text;
        found.rows.push(row);
    }
    Ok(found)
}
