//! A library's name, and the one link a sandbox binds through (#1112): a
//! library's name that leads to a library file beside it. The host that
//! names what a yes shows and the sandbox that binds it ask here.
use std::path::{Path, PathBuf};

/// Whether `path` is named like a shared library: `x.so` or `x.so.1.2`.
pub fn named_library(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| name.ends_with(".so") || name.contains(".so."))
}

/// The file `path` leads to, when `path` is a link with a library's name to
/// a file with a library's name in the same folder; none for anything else.
pub fn library_link(path: &Path) -> Option<PathBuf> {
    std::fs::read_link(path).ok()?;
    let file = std::fs::canonicalize(path).ok()?;
    let fits = named_library(path)
        && named_library(&file)
        && file.parent() == path.parent()
        && file.is_file();
    fits.then_some(file)
}
