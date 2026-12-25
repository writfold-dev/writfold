//! Reading the lines a code citation pins: the blob at `<commit>:<path>`
//! and the span digest of the cited lines (each trimmed, empty lines
//! dropped, joined by LF), for any number of spans with one batch check and
//! one blob read. `cite make` and the Tuft adapter both use it.
use crate::error::{KbError, Result};
use crate::workspace::{CANCELLED, budgets};
use std::path::Path;
use writfold_domain::GitObjectId;
use writfold_runtime::git::start::Programs;
use writfold_runtime::git::{GitExecutable, KbRepository, kb_batch_check, pinned_blobs};
use writfold_sources::citations::{Lines, Spanned, span_of};

/// One span to cite: a repository path and its lines.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Span {
    pub path: String,
    pub lines: Lines,
}

/// A blob and its bytes.
pub type Blob = (GitObjectId, Vec<u8>);

/// The blob at `<commit>:<path>` for each path, with its bytes (`None` when
/// the path holds no blob).
pub fn blobs(
    git: &GitExecutable<'_>,
    git_dir: &Path,
    commit: &str,
    paths: &[&str],
) -> Result<Vec<Option<Blob>>> {
    let reads = KbRepository {
        git_dir,
        work_tree: None,
        programs: Programs::Off,
    };
    let names: Vec<String> = paths.iter().map(|p| format!("{commit}:{p}")).collect();
    let found = kb_batch_check(git, reads, &names, budgets()?, &CANCELLED)?;
    let ids: Vec<GitObjectId> = found
        .iter()
        .flatten()
        .filter(|(_, kind)| kind == "blob")
        .map(|(id, _)| id.clone())
        .collect();
    let mut read = pinned_blobs(git, git_dir, &ids, budgets()?, &CANCELLED)?.into_iter();
    let mut out = Vec::with_capacity(found.len());
    for answer in found {
        out.push(match answer {
            Some((id, kind)) if kind == "blob" => {
                let bytes = read
                    .next()
                    .ok_or_else(|| KbError::Usage("git returned fewer blobs than asked".into()))?;
                Some((id, bytes))
            }
            _ => None,
        });
    }
    Ok(out)
}

/// Read every span's file at `commit` and digest its cited lines, in the
/// order asked.
pub fn spans(
    git: &GitExecutable<'_>,
    git_dir: &Path,
    commit: &str,
    wanted: &[Span],
) -> Result<Vec<Spanned>> {
    let mut paths: Vec<&str> = wanted.iter().map(|s| s.path.as_str()).collect();
    paths.sort_unstable();
    paths.dedup();
    let read = blobs(git, git_dir, commit, &paths)?;
    let mut out = Vec::with_capacity(wanted.len());
    for want in wanted {
        let found = paths
            .binary_search(&want.path.as_str())
            .ok()
            .and_then(|i| read.get(i))
            .and_then(Option::as_ref);
        let Some((blob, bytes)) = found else {
            return Err(KbError::Refused(format!(
                "{} is not a file at {commit}",
                want.path
            )));
        };
        out.push(span_of(
            &want.path,
            want.lines,
            blob.as_str(),
            bytes,
            commit,
        )?);
    }
    Ok(out)
}
