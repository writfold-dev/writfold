//! Bind a decision, relationship or run manifest to the same snapshot as the indexed
//! fields. Never combine a duplicate winner or a newer file with older facts.
use crate::index::{IndexState, query::Rec};
use crate::session::Session;
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Component, Path};

const CAP: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Gap {
    Limit,
    Unreadable,
}

/// Exact record identity, not a user lookup (aliases and prefixes don't count).
pub(crate) fn read(session: &Session<'_>, rec: &Rec) -> Result<String, Gap> {
    if matches!(session.index, IndexState::Behind(_)) {
        return Err(Gap::Unreadable);
    }
    bound(&session.conn, &session.ws.root, rec)
}

fn bound(conn: &Connection, root: &Path, rec: &Rec) -> Result<String, Gap> {
    let sql = "SELECT f.sha256 FROM files f JOIN claims c ON c.path = f.path
               WHERE c.id = ?1 AND c.path = ?2 AND c.kind = ?3 AND f.parse_status = 'ok'
               AND NOT EXISTS (SELECT 1 FROM claims WHERE id = ?1 AND path <> ?2)";
    // Both a failed lookup and a non-unique claim leave the source unbound.
    let Ok(hash) = conn.prepare_cached(sql).and_then(|mut stmt| {
        stmt.query_row([&rec.id, &rec.path, &rec.kind], |row| {
            row.get::<_, Vec<u8>>(0)
        })
    }) else {
        return Err(Gap::Unreadable);
    };
    let mut path = root.to_owned();
    for part in Path::new(&rec.path).components() {
        let Component::Normal(name) = part else {
            return Err(Gap::Unreadable);
        };
        path.push(name);
        if path.is_symlink() {
            return Err(Gap::Unreadable);
        }
    }
    if !path.is_file() {
        return Err(Gap::Unreadable);
    }
    let mut bytes = Vec::new();
    let Ok(limit) = u64::try_from(CAP + 1) else {
        return Err(Gap::Limit);
    };
    if std::fs::File::open(path)
        .and_then(|f| f.take(limit).read_to_end(&mut bytes))
        .is_err()
    {
        return Err(Gap::Unreadable);
    }
    if bytes.len() > CAP {
        return Err(Gap::Limit);
    }
    if Sha256::digest(&bytes).as_slice() != hash {
        return Err(Gap::Unreadable);
    }
    match String::from_utf8(bytes) {
        Ok(text) => Ok(text),
        Err(_) => Err(Gap::Unreadable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn only_the_unique_snapshot_bytes_within_the_limit_are_read()
    -> Result<(), Box<dyn std::error::Error>> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(
            "CREATE TABLE files(path TEXT PRIMARY KEY, sha256 BLOB, parse_status TEXT);
             CREATE TABLE claims(path TEXT PRIMARY KEY, id TEXT, kind TEXT);
             INSERT INTO claims VALUES ('note.md','decision/one','decision');",
        )?;
        let rec = Rec {
            id: "decision/one".into(),
            path: "note.md".into(),
            kind: "decision".into(),
            ..Rec::default()
        };
        let root = std::env::temp_dir().join(format!(
            "writfold-binding-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        fs::create_dir(&root)?;
        let path = root.join(&rec.path);
        let original = "a".repeat(CAP);
        db.execute(
            "INSERT INTO files VALUES ('note.md', ?1, 'ok')",
            [Sha256::digest(original.as_bytes()).to_vec()],
        )?;
        assert_eq!(bound(&db, &root, &rec), Err(Gap::Unreadable));
        fs::write(&path, &original)?;
        assert_eq!(bound(&db, &root, &rec).as_deref(), Ok(original.as_str()));
        db.execute(
            "INSERT INTO claims VALUES ('other.md','decision/one','decision')",
            [],
        )?;
        assert_eq!(bound(&db, &root, &rec), Err(Gap::Unreadable));
        db.execute("DELETE FROM claims WHERE path = 'other.md'", [])?;
        fs::write(&path, "b".repeat(CAP))?;
        assert_eq!(bound(&db, &root, &rec), Err(Gap::Unreadable));
        fs::write(&path, "a".repeat(CAP + 1))?;
        assert_eq!(bound(&db, &root, &rec), Err(Gap::Limit));
        fs::remove_file(&path)?;
        fs::write(root.join("alias"), original)?;
        std::os::unix::fs::symlink(root.join("alias"), &path)?;
        assert_eq!(bound(&db, &root, &rec), Err(Gap::Unreadable));
        fs::remove_dir_all(&root)?;
        Ok(())
    }
}
