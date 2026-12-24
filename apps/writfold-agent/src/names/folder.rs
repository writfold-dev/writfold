//! Folders in the file list (#1045): those above the files a walk found,
//! and one folder read directly once it is typed, whatever the walk
//! reached. All of it runs on the names thread.
use std::collections::BTreeSet;
use std::path::Path;
use writfold_harness_view::paths;

/// The most entries read of one folder.
const MOST: usize = 10_000;

/// The files, and every folder above one of them.
pub fn with_folders(files: Vec<String>) -> BTreeSet<String> {
    let mut entries = BTreeSet::new();
    for file in files {
        for (slash, _) in file.match_indices('/') {
            if let Some(folder) = file.get(..=slash)
                && !entries.contains(folder)
            {
                entries.insert(folder.to_owned());
            }
        }
        entries.insert(file);
    }
    entries
}

/// `name` as the path of a file or folder of the tree, if it is one.
pub fn named(tree: &Path, name: &str) -> Option<String> {
    let at = tree.join(name);
    if at.is_file() {
        return Some(name.to_owned());
    }
    let folder = name.strip_suffix('/').unwrap_or(name);
    at.is_dir().then(|| format!("{folder}/"))
}

/// The rows of what `folder` holds that match `rest`, and how many do;
/// folders first while no letter is typed. None when it is no folder of the
/// tree.
pub fn rows(tree: &Path, folder: &str, rest: &str) -> Option<(Vec<String>, usize)> {
    let tree = std::fs::canonicalize(tree).ok()?;
    let at = std::fs::canonicalize(tree.join(folder)).ok()?;
    if !at.starts_with(&tree) {
        return None;
    }
    let mut names: Vec<String> = (std::fs::read_dir(at).ok()?)
        .take(MOST)
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            let folder = entry.file_type().ok()?.is_dir();
            (name != ".git").then(|| match folder {
                true => format!("{name}/"),
                false => name,
            })
        })
        .collect();
    let (names, all) = match rest.is_empty() {
        true => {
            names.sort_by_key(|name| (!name.ends_with('/'), name.clone()));
            let all = names.len();
            (names, all)
        }
        false => paths::matching(names.iter(), rest),
    };
    let rows = names.into_iter().map(|name| format!("{folder}/{name}"));
    Some((rows.collect(), all))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_walk_gives_its_folders_too() {
        let entries = with_folders(vec!["a/b/c.rs".to_owned(), "a/d.rs".to_owned()]);
        let entries: Vec<&str> = entries.iter().map(String::as_str).collect();
        assert_eq!(entries, ["a/", "a/b/", "a/b/c.rs", "a/d.rs"]);
    }
}
