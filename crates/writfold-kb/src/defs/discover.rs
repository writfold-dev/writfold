//! Directory listing and evidence-directory classification helpers shared by
//! definitions, catalogs, vocabulary, observations, and gate receipts (#1395).
use crate::defs::Problem;
use std::path::Path;
use writfold_core::inventory::Root;

/// Lists the entry names of a directory: the outer error when it cannot
/// be opened, an inner one for an entry that fails part-way.
pub type Lister = fn(&Path) -> std::io::Result<Vec<std::io::Result<String>>>;

/// [`Lister`] over the filesystem.
pub fn list(dir: &Path) -> std::io::Result<Vec<std::io::Result<String>>> {
    let entries = std::fs::read_dir(dir)?;
    Ok(entries
        .map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned()))
        .collect())
}

/// How a root reads: absent (not found), or its names and, when it could
/// not be listed in full, why. A dangling link and a non-directory are
/// unreadable, not absent.
pub fn classify(dir: &Path, lister: Lister) -> (Root, Vec<String>, Option<String>) {
    match std::fs::symlink_metadata(dir) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (Root::Absent, Vec::new(), None);
        }
        Err(error) => return (Root::Unreadable, Vec::new(), Some(error.to_string())),
        Ok(_) => {}
    }
    match std::fs::metadata(dir) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return (Root::Unreadable, Vec::new(), Some("not a directory".into())),
        Err(error) => {
            return (
                Root::Unreadable,
                Vec::new(),
                Some(format!("a link whose target cannot be read: {error}")),
            );
        }
    }
    let entries = match lister(dir) {
        Ok(entries) => entries,
        Err(error) => return (Root::Unreadable, Vec::new(), Some(error.to_string())),
    };
    let mut names = Vec::new();
    let mut failed = None;
    for entry in entries {
        match entry {
            Ok(name) => names.push(name),
            Err(error) => failed = failed.or(Some(format!("an entry failed part-way: {error}"))),
        }
    }
    match failed {
        Some(why) => (Root::Unreadable, names, Some(why)),
        None => (Root::Listed, names, None),
    }
}

/// The `.json` names of a run's evidence directory (receipts, statements,
/// covers, delivery checks, observations), sorted, and why it could not be
/// listed in full (#67). An absent directory holds no evidence and is
/// complete; a partial listing is never read as complete.
pub fn evidence(dir: &Path, lister: Lister) -> (Vec<String>, Option<String>) {
    let (_, mut names, why) = classify(dir, lister);
    names.retain(|n| n.ends_with(".json") && !n.starts_with('.'));
    names.sort();
    (names, why)
}

/// The error an evidence directory listed only in part reads as: one
/// invalid row, so no aggregate answer over it reads clean (#67).
pub fn unlisted_evidence(why: &str) -> String {
    format!("the directory could not be listed in full ({why}); evidence in it may be missing")
}

/// The problem an unreadable directory adds (`path` relative to its root,
/// `shown` with the root's prefix): one per directory, counted as invalid
/// wherever problems are, so no aggregate answer is positive meanwhile.
pub fn unlisted(path: &str, shown: &str, why: &str) -> Problem {
    Problem::whole(
        path,
        shown,
        "file.unlisted",
        format!(
            "{shown} could not be listed ({why}); what it defines is not known, so no answer that needs all of it can be complete: make it a readable directory, or remove it if it defines nothing"
        ),
    )
}
