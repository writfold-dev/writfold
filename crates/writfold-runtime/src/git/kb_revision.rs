//! The commit of this clone that holds a cited revision of a KB file
//! (#256, RFC 2026-12-03-record-revisions): the route to an earlier
//! revision's text through `--at COMMIT`.
//!
//! One `log --all --find-object` spawn, newest first. A commit holds the
//! revision when its raw diff writes that blob at the path. Nothing here
//! fetches or writes; an object this clone lacks simply finds no commit.
use super::kb::{KbRepository, read};
use super::{GitBudgets, GitError, GitExecutable};
use std::sync::atomic::AtomicBool;

/// The newest commit of any ref of this clone whose tree took `blob` at
/// `path` (repository-relative), or `None` when no commit here did. A
/// `blob` that is not a full hexadecimal object ID finds nothing.
pub fn kb_revision_commit(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    path: &str,
    blob: &str,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Option<String>, GitError> {
    if !matches!(blob.len(), 40 | 64) || !blob.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(None);
    }
    let find = format!("--find-object={blob}");
    let args = [
        "log",
        "--all",
        "--no-color",
        "--no-renames",
        "--raw",
        "--no-abbrev",
        "-z",
        "--format=%x1e%H",
        find.as_str(),
        "--",
        path,
    ];
    let output = read(executable, repository, &args, &[], budgets, cancelled)?;
    Ok(holding(&String::from_utf8_lossy(&output), path, blob))
}

/// The first commit in `log -z --raw` output whose raw entry for `path`
/// has `blob` as its new object.
fn holding(text: &str, path: &str, blob: &str) -> Option<String> {
    for chunk in text.split('\u{1e}').filter(|c| !c.is_empty()) {
        let mut fields = chunk.split('\0');
        let head = fields.next().unwrap_or_default();
        let commit = head.lines().next().unwrap_or_default().trim();
        let mut meta = head.lines().skip(1).collect::<Vec<_>>().join("");
        for field in fields {
            if meta.trim_start().starts_with(':') {
                let new = meta.split_whitespace().nth(3);
                if field == path && new == Some(blob) && !commit.is_empty() {
                    return Some(commit.to_owned());
                }
                meta.clear();
            } else {
                meta = field.to_owned();
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::holding;

    #[test]
    fn finds_the_commit_that_wrote_the_blob_at_the_path() {
        let old = "a".repeat(40);
        let new = "b".repeat(40);
        let zero = "0".repeat(40);
        let text = format!(
            "\u{1e}c2\n\n:100644 100644 {old} {new} M\0kb/d.md\0\
             \u{1e}c1\n\n:000000 100644 {zero} {old} A\0kb/d.md\0"
        );
        assert_eq!(holding(&text, "kb/d.md", &old), Some("c1".into()));
        assert_eq!(holding(&text, "kb/d.md", &new), Some("c2".into()));
        assert_eq!(holding(&text, "kb/e.md", &old), None);
        assert_eq!(holding("", "kb/d.md", &old), None);
    }
}
