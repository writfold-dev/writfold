//! Where a program is found: what the sandbox's `PATH` holds, and the first
//! program of a name in a list of folders.
use std::path::{Path, PathBuf};

/// The folders on the sandbox's own `PATH`, in order.
pub fn dirs(roots: &super::Roots) -> Vec<PathBuf> {
    let standard = ["/usr/local/bin", "/usr/bin", "/bin"].map(PathBuf::from);
    roots.search_path().into_iter().chain(standard).collect()
}

/// The first program called `name` in `dirs`.
pub fn find(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    (dirs.iter().map(|dir| dir.join(name))).find(|file| is_program(file))
}

/// Whether `file` is a program: a file with an execute bit.
fn is_program(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(file)
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}
