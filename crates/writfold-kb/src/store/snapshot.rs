//! Snapshots in a store (stores-next spec, section 2): the clone's work
//! tree and shell quoting. The record and its layout
//! (`writfold-snapshot/1`) are `writfold_sources::snapshot`; the flow and
//! the decision are [`crate::write::snapshot`]. Tested, not proved.
use std::path::{Path, PathBuf};

/// The work tree of the clone whose Git directory is `git_dir`, if any.
pub fn work_tree(git_dir: &Path) -> Option<PathBuf> {
    if git_dir.file_name()? == ".git" {
        return std::fs::canonicalize(git_dir.parent()?).ok();
    }
    let linked = std::fs::read_to_string(git_dir.join("gitdir")).ok()?;
    std::fs::canonicalize(Path::new(linked.trim()).parent()?).ok()
}

/// `text`, safe for a POSIX shell.
pub fn quote(text: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-:@=+,~".contains(c);
    match !text.is_empty() && text.chars().all(plain) {
        true => text.to_owned(),
        false => format!("'{}'", text.replace('\'', "'\\''")),
    }
}

#[cfg(test)]
mod tests {
    use super::quote;

    #[test]
    fn quotes_for_a_shell() {
        assert_eq!(quote("snapshots/a-b/x.html"), "snapshots/a-b/x.html");
        assert_eq!(quote("it's here"), "'it'\\''s here'");
        assert_eq!(quote(""), "''");
    }
}
