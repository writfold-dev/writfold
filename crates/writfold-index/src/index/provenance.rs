//! Phase A indexing and typed reads of `writfold-provenance/1` records (#1405).
use crate::error::Result;
use rusqlite::{Connection, Row, Transaction};
use std::collections::BTreeSet;
use writfold_records::provenance::{self, CallRef};

/// One indexed `writfold-provenance/1` record row.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IndexedRecord {
    pub kb_path: String,
    pub commit: String,
    pub repo: Option<String>,
    pub run: Option<String>,
    pub step: Option<String>,
    pub session: Option<String>,
    pub stands_for: Option<String>,
    pub truncated: bool,
}

/// One indexed provenance hunk joined with its owning record metadata.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IndexedHunk {
    pub kb_path: String,
    pub commit: String,
    pub file_path: String,
    pub start_line: u32,
    pub end_line: u32,
    pub digest: String,
    pub attribution: String,
    pub calls: Vec<CallRef>,
    pub note: Option<String>,
    pub run: Option<String>,
    pub step: Option<String>,
    pub session: Option<String>,
    pub truncated: bool,
}

/// Insert Phase A provenance rows for one parsed `Kind::Provenance` file.
pub(super) fn insert(
    tx: &Transaction<'_>,
    kb_path: &str,
    bytes: &std::result::Result<Vec<u8>, String>,
) -> rusqlite::Result<()> {
    let Ok(raw) = bytes else {
        return Ok(());
    };
    let Ok(text) = std::str::from_utf8(raw) else {
        return Ok(());
    };
    let Ok(rec) = provenance::parse(text) else {
        return Ok(());
    };
    tx.prepare_cached("INSERT INTO provenance_records VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)")?
        .execute((
            kb_path,
            &rec.commit,
            &rec.repo,
            &rec.run,
            &rec.step,
            &rec.session,
            &rec.stands_for,
            i64::from(rec.truncated),
        ))?;
    let mut stmt = tx.prepare_cached(
        "INSERT INTO provenance_hunks VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
    )?;
    for (ord, hunk) in rec.hunks.iter().enumerate() {
        let calls = provenance::encode_calls(&hunk.calls);
        stmt.execute((
            kb_path,
            ord,
            &rec.commit,
            &hunk.path,
            hunk.start_line,
            hunk.end_line,
            &hunk.digest,
            &hunk.attribution,
            &calls,
            &hunk.note,
        ))?;
    }
    Ok(())
}

fn hunk_row(row: &Row<'_>) -> rusqlite::Result<IndexedHunk> {
    let calls_raw: String = row.get(7)?;
    let truncated: i64 = row.get(12)?;
    Ok(IndexedHunk {
        kb_path: row.get(0)?,
        commit: row.get(1)?,
        file_path: row.get(2)?,
        start_line: row.get(3)?,
        end_line: row.get(4)?,
        digest: row.get(5)?,
        attribution: row.get(6)?,
        calls: provenance::decode_calls(&calls_raw),
        note: row.get(8)?,
        run: row.get(9)?,
        step: row.get(10)?,
        session: row.get(11)?,
        truncated: truncated != 0,
    })
}

const HUNK_SELECT: &str = "SELECT h.path, h.commit_sha, h.file_path, h.start_line, h.end_line, \
    h.digest, h.attribution, h.calls, h.note, r.run_id, r.step_id, r.session_id, r.truncated \
    FROM provenance_hunks h \
    JOIN provenance_records r ON r.path = h.path";

/// All indexed provenance hunks for `(commit, file_path)` ordered canonically.
pub fn hunks_for_commit(
    conn: &Connection,
    commit: &str,
    file_path: &str,
) -> Result<Vec<IndexedHunk>> {
    let sql = format!(
        "{HUNK_SELECT} WHERE h.commit_sha = ?1 AND h.file_path = ?2 \
         ORDER BY h.path, h.ord"
    );
    let mut stmt = conn.prepare_cached(&sql)?;
    let found = stmt
        .query_map((commit, file_path), hunk_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(found)
}

/// All indexed provenance hunks matching a content `digest` (optionally
/// filtered to `file_path`), for rewritten-history lookup (amend/rebase/cherry-pick/squash).
pub fn hunks_by_digest(
    conn: &Connection,
    digest: &str,
    file_path: Option<&str>,
) -> Result<Vec<IndexedHunk>> {
    if digest.is_empty() {
        return Ok(Vec::new());
    }
    let found = match file_path {
        Some(path) => {
            let sql = format!(
                "{HUNK_SELECT} WHERE h.digest = ?1 AND h.file_path = ?2 \
                 ORDER BY h.path, h.ord"
            );
            let mut stmt = conn.prepare_cached(&sql)?;
            stmt.query_map((digest, path), hunk_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?
        }
        None => {
            let sql = format!("{HUNK_SELECT} WHERE h.digest = ?1 ORDER BY h.path, h.ord");
            let mut stmt = conn.prepare_cached(&sql)?;
            stmt.query_map([digest], hunk_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?
        }
    };
    Ok(found)
}

/// All provenance records matching `commit`, ordered by KB path.
pub fn records_for_commit(conn: &Connection, commit: &str) -> Result<Vec<IndexedRecord>> {
    let mut stmt = conn.prepare_cached(
        "SELECT path, commit_sha, repo, run_id, step_id, session_id, stands_for, truncated \
         FROM provenance_records WHERE commit_sha = ?1 ORDER BY path",
    )?;
    let found = stmt
        .query_map([commit], |row| {
            let truncated: i64 = row.get(7)?;
            Ok(IndexedRecord {
                kb_path: row.get(0)?,
                commit: row.get(1)?,
                repo: row.get(2)?,
                run: row.get(3)?,
                step: row.get(4)?,
                session: row.get(5)?,
                stands_for: row.get(6)?,
                truncated: truncated != 0,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(found)
}

/// Follow recorded `stands_for` commit-stand-in hops starting from `commit`
/// (bounded to 16 hops, cycle-safe). Returns `(from_commit, to_commit, kb_path)`
/// for each hop traversed.
pub fn stand_in_hops(conn: &Connection, commit: &str) -> Result<Vec<(String, String, String)>> {
    let mut hops = Vec::new();
    let mut visited = BTreeSet::new();
    let mut current = commit.to_owned();
    visited.insert(current.clone());
    for _ in 0..16 {
        let next = records_for_commit(conn, &current)?
            .into_iter()
            .find_map(|rec| rec.stands_for.map(|target| (target, rec.kb_path)));
        let Some((target, kb_path)) = next else {
            break;
        };
        if !visited.insert(target.clone()) {
            break;
        }
        hops.push((current, target.clone(), kb_path));
        current = target;
    }
    Ok(hops)
}
