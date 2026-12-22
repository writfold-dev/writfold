//! What a glob is about (#914). One with no `/` is a file's name and matches
//! at any depth, as in ripgrep and `.gitignore`; one with a `/` is matched
//! from the top of the work tree; and the name of a folder is what is under
//! it. A listing can then say `complete` and be read the way it is meant.
use std::path::{Path, PathBuf};

/// The call that lists `paths`, as the model gives it.
pub fn listing(paths: &str) -> String {
    format!("search {}", serde_json::json!({"paths": paths}))
}

/// Where to look and with which glob: a folder named by the glob becomes the
/// root and needs none.
pub(super) fn of((tree, root): (&Path, &Path), glob: Option<&str>) -> (PathBuf, Option<String>) {
    let Some(glob) = glob else {
        return (root.to_path_buf(), None);
    };
    let plain = glob.trim_start_matches("./");
    let name = plain.trim_end_matches('/');
    if name.is_empty() || name == "." {
        return (root.to_path_buf(), None);
    }
    // From the top of the tree first, then from the folder searched.
    let folder = [tree, root]
        .into_iter()
        .filter_map(|from| std::fs::canonicalize(from.join(name)).ok())
        .find(|dir| dir.is_dir() && dir.starts_with(root));
    match folder {
        Some(folder) => (folder, None),
        None => (root.to_path_buf(), Some(plain.to_owned())),
    }
}

/// A glob that matches more than `glob` does: its last name at any depth,
/// then every file; none past that.
pub(super) fn wider(glob: &str) -> Option<String> {
    let last = glob.trim_end_matches('/').rsplit_once('/');
    match last {
        Some((_, name)) if !name.is_empty() && !name.starts_with("**") => Some(name.to_owned()),
        Some(_) => Some("*".to_owned()),
        None if glob == "*" || glob == "**" => None,
        None => Some("*".to_owned()),
    }
}
