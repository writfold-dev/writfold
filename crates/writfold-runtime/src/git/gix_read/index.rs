//! In-process `.git/index` and ref reads via `gix-index` and `gix-ref` (#1894).
use super::{common_git_dir, detect_hash_kind, to_domain_id};
use crate::git::GitError;
use crate::git::index::IndexEntry;
use std::path::Path;
use writfold_domain::GitObjectId;

/// Stored stat metadata for one index entry, matching `git ls-files --debug`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::git) struct IndexStat {
    pub path: String,
    pub changed: u32,
    pub modified: u32,
    pub inode: u32,
    pub size: u32,
}

/// Open `<git_dir>/index` via `gix-index`. Returns `Ok(None)` if the index
/// cannot be decoded in-process so callers can fall back to native `git`.
fn open_index(git_dir: &Path) -> Result<Option<gix_index::File>, GitError> {
    let path = git_dir.join("index");
    if !path.exists() {
        return Ok(None);
    }
    let kind = detect_hash_kind(git_dir);
    let options = gix_index::decode::Options::default();
    match gix_index::File::at(&path, kind, false, options) {
        Ok(file) => Ok(Some(file)),
        Err(_) => Ok(None),
    }
}

/// In-process `gate_index`: reads `<git_dir>/index` directly (including
/// `ASSUME_VALID`, `SKIP_WORKTREE`, stages 0..=3, and split indexes).
/// Returns `Ok(None)` when the caller should fall back to native `git`
/// (e.g. sparse-index directory entries or unreadable index extension).
#[expect(
    clippy::map_err_ignore,
    reason = "Utf8Error only carries a byte offset; GitError::Malformed names the field"
)]
pub fn read_index(git_dir: &Path) -> Result<Option<Vec<IndexEntry>>, GitError> {
    let index_path = git_dir.join("index");
    if !index_path.exists() {
        return Ok(Some(Vec::new()));
    }
    let Some(file) = open_index(git_dir)? else {
        return Ok(None);
    };
    let mut entries = Vec::with_capacity(file.entries().len());
    for entry in file.entries() {
        if entry.mode.is_sparse() {
            return Ok(None);
        }
        let raw_path: &[u8] = entry.path(&file).as_ref();
        let path = std::str::from_utf8(raw_path)
            .map_err(|_| GitError::Malformed("index path"))?
            .to_owned();
        let stage = u8::try_from(entry.stage_raw()).map_err(|_| GitError::Malformed("stage"))?;
        entries.push(IndexEntry {
            path,
            id: entry.id.to_hex().to_string(),
            mode: entry.mode.bits(),
            stage,
            assumed: entry.flags.contains(gix_index::entry::Flags::ASSUME_VALID),
            skipped: entry.flags.contains(gix_index::entry::Flags::SKIP_WORKTREE),
        });
    }
    Ok(Some(entries))
}

/// In-process index stat reader for `stale::kb_index_stale`, matching
/// `git ls-files --debug -z -- <pathspec>`. Returns `Ok(None)` on fallback.
pub(in crate::git) fn read_index_stats(
    git_dir: &Path,
    pathspec: &str,
) -> Result<Option<Vec<IndexStat>>, GitError> {
    let index_path = git_dir.join("index");
    if !index_path.exists() {
        return Ok(Some(Vec::new()));
    }
    let Some(file) = open_index(git_dir)? else {
        return Ok(None);
    };
    let prefix = match pathspec.trim_end_matches('/') {
        "" | "." => None,
        other if !other.contains(['*', '?', '[', ':']) => Some(other),
        _ => return Ok(None),
    };
    let mut out = Vec::new();
    for entry in file.entries() {
        if entry.mode.is_sparse() {
            return Ok(None);
        }
        let Ok(path) = std::str::from_utf8(entry.path(&file).as_ref()) else {
            continue;
        };
        if let Some(dir) = prefix
            && path != dir
            && !path
                .strip_prefix(dir)
                .is_some_and(|rest| rest.starts_with('/'))
        {
            continue;
        }
        out.push(IndexStat {
            path: path.to_owned(),
            changed: entry.stat.ctime.secs,
            modified: entry.stat.mtime.secs,
            inode: entry.stat.ino,
            size: entry.stat.size,
        });
    }
    Ok(Some(out))
}

/// Resolve `HEAD` (or any full/symbolic ref name) in-process via `gix-ref`,
/// supporting loose refs, `packed-refs`, and linked worktrees.
pub fn resolve_ref(git_dir: &Path, name: &str) -> Result<Option<GitObjectId>, GitError> {
    let common = common_git_dir(git_dir);
    let kind = detect_hash_kind(git_dir);
    let store = if common != git_dir {
        gix_ref::file::Store::for_linked_worktree(git_dir.to_owned(), common, kind)
    } else {
        gix_ref::file::Store::at(git_dir.to_owned(), kind)
    };
    let Ok(Some(mut reference)) = store.try_find(name) else {
        return Ok(None);
    };
    let mut depth = 0usize;
    loop {
        match reference.target {
            gix_ref::Target::Object(id) => return to_domain_id(&id).map(Some),
            gix_ref::Target::Symbolic(target) => {
                depth = depth.saturating_add(1);
                if depth > 16 {
                    return Err(GitError::Malformed("symbolic ref loop"));
                }
                let Ok(Some(next)) = store.try_find(target.as_ref()) else {
                    return Ok(None);
                };
                reference = next;
            }
        }
    }
}
