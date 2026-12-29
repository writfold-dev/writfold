//! In-process read-only Git inspection via pure-Rust `gix-*` subcrates
//! (#1894, RFC `docs/rfcs/2026-12-29-gix-readonly-git.md`).
//!
//! Reads loose and packed objects (over pure-Rust `zlib-rs`), recursive trees,
//! `.git/index` entries and stat metadata, and `HEAD`/ref targets without
//! spawning native `git` subprocesses. Handles linked worktrees via `commondir`
//! and both SHA-1 and SHA-256 object formats.
mod index;

pub(super) use index::read_index_stats;
pub use index::{read_index, resolve_ref};

use super::GitError;
use super::gate::{GateEntry, SizedEntry};
use super::tree::TreeBlob;
use crate::process::ProcessError;
use gix_object::Find as _;
use gix_odb::Header as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use writfold_domain::{GitObjectFormat, GitObjectId};

fn check_cancelled(cancelled: &AtomicBool) -> Result<(), GitError> {
    if cancelled.load(Ordering::Acquire) {
        return Err(GitError::Process(ProcessError::Cancelled));
    }
    Ok(())
}

/// Resolve the common Git directory (`objects/`, `packed-refs`, `config`) for
/// both standalone repositories and linked worktrees (`<git_dir>/commondir`).
pub fn common_git_dir(git_dir: &Path) -> PathBuf {
    let pointer = git_dir.join("commondir");
    let Ok(raw) = std::fs::read_to_string(&pointer) else {
        return git_dir.to_owned();
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return git_dir.to_owned();
    }
    let path = Path::new(trimmed);
    if path.is_absolute() {
        path.to_owned()
    } else {
        git_dir.join(path)
    }
}

fn hash_kind(format: GitObjectFormat) -> gix_hash::Kind {
    match format {
        GitObjectFormat::Sha1 => gix_hash::Kind::Sha1,
        GitObjectFormat::Sha256 => gix_hash::Kind::Sha256,
    }
}

fn domain_format(kind: gix_hash::Kind) -> Result<GitObjectFormat, GitError> {
    match kind {
        gix_hash::Kind::Sha1 => Ok(GitObjectFormat::Sha1),
        gix_hash::Kind::Sha256 => Ok(GitObjectFormat::Sha256),
        _ => Err(GitError::ObjectFormat),
    }
}

/// Detect whether the repository uses SHA-256 (`extensions.objectformat = sha256`)
/// or the default SHA-1 format.
pub fn detect_hash_kind(git_dir: &Path) -> gix_hash::Kind {
    let config_path = common_git_dir(git_dir).join("config");
    let Ok(text) = std::fs::read_to_string(config_path) else {
        return gix_hash::Kind::Sha1;
    };
    let mut in_extensions = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_extensions = trimmed.eq_ignore_ascii_case("[extensions]");
            continue;
        }
        if in_extensions
            && let Some((key, val)) = trimmed.split_once('=')
            && key.trim().eq_ignore_ascii_case("objectformat")
            && val.trim().eq_ignore_ascii_case("sha256")
        {
            return gix_hash::Kind::Sha256;
        }
    }
    gix_hash::Kind::Sha1
}

#[expect(
    clippy::map_err_ignore,
    reason = "gix hex parse error carries only byte position; GitError::Malformed names the field"
)]
fn to_gix_oid(id: &GitObjectId) -> Result<gix_hash::ObjectId, GitError> {
    gix_hash::ObjectId::from_hex(id.as_str().as_bytes())
        .map_err(|_| GitError::Malformed("object id"))
}

#[expect(
    clippy::map_err_ignore,
    reason = "object id validation failure is converted into GitError::Malformed"
)]
fn to_domain_id(oid: &gix_hash::oid) -> Result<GitObjectId, GitError> {
    GitObjectId::new(domain_format(oid.kind())?, oid.to_hex().to_string())
        .map_err(|_| GitError::Malformed("object id"))
}

fn open_odb(git_dir: &Path, format: GitObjectFormat) -> Result<gix_odb::Handle, GitError> {
    let objects = common_git_dir(git_dir).join("objects");
    gix_odb::at(objects, hash_kind(format)).map_err(GitError::Io)
}

/// Resolve `commit` to its root tree OID. When `strict_commit` is true,
/// `commit` must directly be a `Commit` object (matching `rev-parse --verify <id>^{commit}`
/// equality check); otherwise annotated tags are peeled to their commit.
#[expect(
    clippy::map_err_ignore,
    reason = "gix decode/find errors map cleanly to GitError::Malformed / ObjectType"
)]
fn commit_tree_oid(
    odb: &gix_odb::Handle,
    commit: &GitObjectId,
    strict_commit: bool,
) -> Result<gix_hash::ObjectId, GitError> {
    let mut current = to_gix_oid(commit)?;
    let mut buf = Vec::new();
    for _ in 0..16 {
        let Some(data) = odb
            .try_find(&current, &mut buf)
            .map_err(|_| GitError::Malformed("pinned commit"))?
        else {
            return Err(GitError::Malformed("pinned commit"));
        };
        match data.kind {
            gix_object::Kind::Commit => {
                let parsed = gix_object::CommitRef::from_bytes(data.data, current.kind())
                    .map_err(|_| GitError::Malformed("commit object"))?;
                return Ok(parsed.tree());
            }
            gix_object::Kind::Tag if !strict_commit => {
                let tag = gix_object::TagRef::from_bytes(data.data, current.kind())
                    .map_err(|_| GitError::Malformed("tag object"))?;
                current = tag.target();
            }
            _ => return Err(GitError::Malformed("pinned commit")),
        }
    }
    Err(GitError::Malformed("tag peel depth"))
}

/// Walk `tree_oid` recursively in Git tree order, invoking `visit` on every
/// non-tree entry (`(full_path_bytes, mode_u32, entry_kind, oid)`).
#[expect(
    clippy::map_err_ignore,
    reason = "gix tree decode errors map directly to GitError::Malformed"
)]
fn walk_tree(
    odb: &gix_odb::Handle,
    tree_oid: gix_hash::ObjectId,
    prefix: &mut Vec<u8>,
    cancelled: &AtomicBool,
    visit: &mut impl FnMut(
        &[u8],
        u32,
        gix_object::tree::EntryKind,
        gix_hash::ObjectId,
    ) -> Result<(), GitError>,
) -> Result<(), GitError> {
    check_cancelled(cancelled)?;
    let mut buf = Vec::new();
    let Some(data) = odb
        .try_find(&tree_oid, &mut buf)
        .map_err(|_| GitError::Malformed("tree object"))?
    else {
        return Err(GitError::Malformed("missing tree object"));
    };
    if data.kind != gix_object::Kind::Tree {
        return Err(GitError::ObjectType);
    }
    let kind = tree_oid.kind();
    let iter = gix_object::TreeRefIter::from_bytes(data.data, kind);
    let prefix_len = prefix.len();
    for entry in iter {
        let entry = entry.map_err(|_| GitError::Malformed("tree entry"))?;
        prefix.truncate(prefix_len);
        if prefix_len > 0 {
            prefix.push(b'/');
        }
        prefix.extend_from_slice(entry.filename.as_ref());
        let entry_kind = entry.mode.kind();
        let entry_oid = entry.oid.to_owned();
        if entry_kind == gix_object::tree::EntryKind::Tree {
            walk_tree(odb, entry_oid, prefix, cancelled, visit)?;
        } else {
            let mode = u32::from(entry.mode.value());
            visit(prefix.as_slice(), mode, entry_kind, entry_oid)?;
        }
    }
    prefix.truncate(prefix_len);
    Ok(())
}

/// In-process `gate_ls_tree`: every non-tree entry of `commit` recursively.
#[expect(
    clippy::map_err_ignore,
    reason = "Utf8Error only carries a byte offset; GitError::Malformed names the field"
)]
pub fn ls_tree(
    git_dir: &Path,
    commit: &GitObjectId,
    cancelled: &AtomicBool,
) -> Result<Vec<GateEntry>, GitError> {
    let odb = open_odb(git_dir, commit.format())?;
    let root = commit_tree_oid(&odb, commit, false)?;
    let mut entries = Vec::new();
    let mut prefix = Vec::new();
    walk_tree(
        &odb,
        root,
        &mut prefix,
        cancelled,
        &mut |path, mode, _, oid| {
            let path = std::str::from_utf8(path)
                .map_err(|_| GitError::Malformed("tree path"))?
                .to_owned();
            entries.push(GateEntry {
                path,
                id: oid.to_hex().to_string(),
                mode,
            });
            Ok(())
        },
    )?;
    Ok(entries)
}

/// In-process `store_ls_tree`: every blob (regular, executable, symlink) of
/// `commit` recursively with its exact byte size from object headers.
#[expect(
    clippy::map_err_ignore,
    reason = "gix header and UTF-8 errors map to GitError::Malformed"
)]
pub fn sized_ls_tree(
    git_dir: &Path,
    commit: &GitObjectId,
    cancelled: &AtomicBool,
) -> Result<Vec<SizedEntry>, GitError> {
    let odb = open_odb(git_dir, commit.format())?;
    let root = commit_tree_oid(&odb, commit, false)?;
    let mut entries = Vec::new();
    let mut prefix = Vec::new();
    walk_tree(
        &odb,
        root,
        &mut prefix,
        cancelled,
        &mut |path, _, kind, oid| {
            if kind == gix_object::tree::EntryKind::Commit {
                return Ok(());
            }
            let path = std::str::from_utf8(path)
                .map_err(|_| GitError::Malformed("tree path"))?
                .to_owned();
            let header = odb
                .try_header(&oid)
                .map_err(|_| GitError::Malformed("ls-tree size"))?
                .ok_or(GitError::Malformed("ls-tree size"))?;
            if header.kind() != gix_object::Kind::Blob {
                return Ok(());
            }
            entries.push(SizedEntry {
                path,
                id: oid.to_hex().to_string(),
                size: header.size(),
            });
            Ok(())
        },
    )?;
    Ok(entries)
}

/// In-process `pinned_tree_and_links` / `resolved_tree`: blobs sorted in
/// strict binary path order plus gitlink paths.
#[expect(
    clippy::map_err_ignore,
    reason = "non-UTF-8 paths return UnsupportedProfile matching native tree.rs"
)]
pub fn pinned_tree_and_links(
    git_dir: &Path,
    commit: &GitObjectId,
    strict_commit: bool,
    cancelled: &AtomicBool,
) -> Result<(Vec<TreeBlob>, Vec<String>), GitError> {
    let odb = open_odb(git_dir, commit.format())?;
    let root = commit_tree_oid(&odb, commit, strict_commit)?;
    let mut blobs = Vec::new();
    let mut links = Vec::new();
    let mut prefix = Vec::new();
    walk_tree(
        &odb,
        root,
        &mut prefix,
        cancelled,
        &mut |path, mode, kind, oid| {
            if kind == gix_object::tree::EntryKind::Commit {
                links.push(String::from_utf8_lossy(path).into_owned());
                return Ok(());
            }
            let path = std::str::from_utf8(path)
                .map_err(|_| GitError::UnsupportedProfile("non-UTF-8 path in pinned tree"))?
                .to_owned();
            let blob = to_domain_id(&oid)?;
            blobs.push(TreeBlob { path, blob, mode });
            Ok(())
        },
    )?;
    blobs.sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
    if blobs.windows(2).any(|w| w[0].path == w[1].path) {
        return Err(GitError::Malformed("duplicate path in pinned tree"));
    }
    Ok((blobs, links))
}

/// In-process `pinned_blobs`: exact bytes of each blob in `ids`, in order.
#[expect(
    clippy::map_err_ignore,
    reason = "gix lookup errors map cleanly to GitError::ObjectType / Malformed"
)]
pub fn pinned_blobs(
    git_dir: &Path,
    ids: &[GitObjectId],
    cancelled: &AtomicBool,
) -> Result<Vec<Vec<u8>>, GitError> {
    let Some(first) = ids.first() else {
        return Ok(Vec::new());
    };
    let odb = open_odb(git_dir, first.format())?;
    let mut out = Vec::with_capacity(ids.len());
    let mut buf = Vec::new();
    for id in ids {
        check_cancelled(cancelled)?;
        let oid = to_gix_oid(id)?;
        let Some(data) = odb
            .try_find(&oid, &mut buf)
            .map_err(|_| GitError::Malformed("cat-file body"))?
        else {
            return Err(GitError::ObjectType);
        };
        if data.kind != gix_object::Kind::Blob {
            return Err(GitError::ObjectType);
        }
        out.push(data.data.to_vec());
    }
    Ok(out)
}
