//! The index of the user's own repository, read for `writfold kb gate`:
//! what Git tracks at each path, and the marks that keep a path out of
//! `git status`. One supervised `ls-files` in the closed environment.
use super::kb::read;
use super::{GitBudgets, GitError, GitExecutable, KbRepository};
use std::sync::atomic::AtomicBool;

/// One entry of the index: a path Git tracks, with the mode and object
/// the index holds for it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IndexEntry {
    pub path: String,
    pub id: String,
    pub mode: u32,
    /// 0, or 1 to 3 for a path of a merge that is not settled.
    pub stage: u8,
    /// Git was told to take the file as unchanged without looking
    /// (`update-index --assume-unchanged`).
    pub assumed: bool,
    /// Git was told to leave the file alone (`update-index
    /// --skip-worktree`, which sparse checkout sets for what it leaves
    /// out).
    pub skipped: bool,
}

/// Every entry of the index with its flags, as top-relative paths. Reads
/// `<git_dir>/index` in-process via `gix-index` (#1894), falling back to
/// supervised `git ls-files -s -v -z --full-name` only when an unsupported
/// sparse-directory index entry or extension is encountered. Non-UTF-8 paths
/// are refused.
pub fn gate_index(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<IndexEntry>, GitError> {
    if let Some(entries) = super::gix_read::read_index(repository.git_dir)? {
        return Ok(entries);
    }
    gate_index_native(executable, repository, budgets, cancelled)
}

/// Native `git ls-files -s -v -z --full-name` reference implementation for
/// fallback and differential parity testing (#1894).
pub fn gate_index_native(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<IndexEntry>, GitError> {
    let args = ["ls-files", "-s", "-v", "-z", "--full-name"];
    parse_index(&read(
        executable,
        repository,
        &args,
        &[],
        budgets,
        cancelled,
    )?)
}

#[expect(
    clippy::map_err_ignore,
    reason = "Utf8Error only carries a byte offset; the refusal names the field that was not UTF-8"
)]
fn parse_index(output: &[u8]) -> Result<Vec<IndexEntry>, GitError> {
    let mut entries = Vec::new();
    for record in output.split(|&b| b == 0).filter(|r| !r.is_empty()) {
        let line = std::str::from_utf8(record).map_err(|_| GitError::Malformed("index path"))?;
        let entry = line.split_once('\t').and_then(|(meta, path)| {
            let mut fields = meta.split(' ');
            let tag = fields.next()?.chars().next()?;
            let mode = u32::from_str_radix(fields.next()?, 8).ok()?;
            let id = fields.next()?.to_owned();
            Some(IndexEntry {
                path: path.to_owned(),
                id,
                mode,
                stage: fields.next()?.parse().ok()?,
                assumed: tag.is_ascii_lowercase(),
                skipped: tag.eq_ignore_ascii_case(&'s'),
            })
        });
        entries.push(entry.ok_or(GitError::Malformed("ls-files entry"))?);
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::parse_index;

    #[test]
    fn an_index_entry_has_its_mode_object_stage_and_marks() -> Result<(), super::GitError> {
        // As `ls-files -s -v -z` prints: a small letter for a path taken
        // as unchanged, `S` or `s` for one left alone; a path of a merge
        // that is not settled has a stage.
        let raw = b"H 100644 aa 0\ta b\0h 100755 bb 0\tb\0S 120000 cc 0\tc\0\
s 160000 dd 0\td\0M 100644 ee 2\te\0";
        let seen: Vec<_> = (parse_index(raw)?.into_iter())
            .map(|e| (e.path, e.mode, e.id, e.stage, e.assumed, e.skipped))
            .collect();
        let entry = |path: &str, mode, id: &str, stage, assumed, skipped| {
            (
                path.to_owned(),
                mode,
                id.to_owned(),
                stage,
                assumed,
                skipped,
            )
        };
        assert_eq!(
            seen,
            [
                entry("a b", 0o100_644, "aa", 0, false, false),
                entry("b", 0o100_755, "bb", 0, true, false),
                entry("c", 0o120_000, "cc", 0, false, true),
                entry("d", 0o160_000, "dd", 0, true, true),
                entry("e", 0o100_644, "ee", 2, false, false),
            ]
        );
        assert!(parse_index(b"H 100644 aa\tno stage\0").is_err());
        assert!(parse_index(b"H 100644 aa 0 no tab\0").is_err());
        Ok(())
    }
}
