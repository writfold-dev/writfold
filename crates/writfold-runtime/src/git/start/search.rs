//! The folders of a `PATH`, each by its real place. Git is given these and
//! not what the variable says, so a link on the way that a session can turn
//! elsewhere changes nothing afterwards; and since a real place stays what it
//! is, each `PATH` is resolved once. A folder on a slow mount (a Windows
//! drive under WSL) would cost every Git start otherwise. A folder that
//! appears later is not seen until a restart. Nor is a link that the
//! operator turns elsewhere: a restart reads it again.
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt as _;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

static RESOLVED: LazyLock<Mutex<HashMap<OsString, Arc<[PathBuf]>>>> = LazyLock::new(Mutex::default);

/// The folders of `search` that are there, in order, without a relative one.
fn real(search: &OsStr) -> Arc<[PathBuf]> {
    let mut resolved = RESOLVED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = resolved.get(search) {
        return Arc::clone(known);
    }
    let folders: Arc<[PathBuf]> = std::env::split_paths(search)
        .filter(|folder| folder.is_absolute())
        .filter_map(|folder| std::fs::canonicalize(folder).ok())
        // A `:` cannot be written in a `PATH`.
        .filter(|folder| !folder.as_os_str().as_bytes().contains(&b':'))
        .collect();
    resolved.insert(search.to_owned(), Arc::clone(&folders));
    folders
}

/// `search` by real places, without the folders a session can write now.
pub(super) fn closed_to_sessions(search: &OsStr) -> OsString {
    let folders = real(search);
    let kept = (folders.iter()).filter(|folder| !crate::git::host::open_to_session(folder));
    std::env::join_paths(kept).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::real;
    use crate::testdir::Dir;

    /// A link in a `PATH` is its target from the first look on: turning it
    /// elsewhere changes nothing, and a relative or missing folder is none.
    #[test]
    fn a_folder_of_the_path_is_its_real_place_and_stays_it() -> std::io::Result<()> {
        let dir = Dir::new("path-real")?;
        let at = std::fs::canonicalize(dir.path())?;
        for name in ["tools", "other"] {
            std::fs::create_dir(at.join(name))?;
        }
        let link = at.join("link");
        std::os::unix::fs::symlink(at.join("tools"), &link)?;
        let search = std::env::join_paths([
            link.clone(),
            "relative".into(),
            at.join("missing"),
            at.join("other"),
        ])
        .map_err(std::io::Error::other)?;
        let expected = [at.join("tools"), at.join("other")];
        assert_eq!(real(&search)[..], expected);
        std::fs::remove_file(&link)?;
        std::os::unix::fs::symlink(at.join("missing"), &link)?;
        assert_eq!(real(&search)[..], expected);
        Ok(())
    }
}
