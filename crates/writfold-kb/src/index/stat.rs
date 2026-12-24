//! A file that was written while the index read it (#1278).
//!
//! A build and a refresh observe the KB, read files, observe again, and
//! store what they derived if the two observations agree. A file that is
//! changed after the first observation and put back before the second is
//! in neither, and its bytes of the middle would be stored under a pin
//! that does not have them. So each file's metadata is taken before its
//! bytes are read and again after the second observation: a file whose
//! metadata differs was written meanwhile and is read again. Writing a
//! file back sets its change time, which a user cannot set.
//!
//! Not told apart: two writes and the read between them that fall into
//! one tick of a file system's timestamps and leave the size as it was.
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

/// What the file system says of a file: size, modification and change
/// time, inode. `None`: there is no such file, or it cannot be asked.
type Seen = Option<[i128; 4]>;

/// The metadata of files, by path inside the KB.
pub type Taken = BTreeMap<String, Seen>;

fn seen(root: &Path, path: &str) -> Seen {
    let meta = std::fs::metadata(root.join(path)).ok()?;
    let nanos = |seconds: i64, nanos: i64| i128::from(seconds) * 1_000_000_000 + i128::from(nanos);
    Some([
        i128::from(meta.size()),
        nanos(meta.mtime(), meta.mtime_nsec()),
        nanos(meta.ctime(), meta.ctime_nsec()),
        i128::from(meta.ino()),
    ])
}

/// Take the metadata of `paths` under `root`, before their bytes are read.
pub fn take<'a>(root: &Path, paths: impl IntoIterator<Item = &'a String>) -> Taken {
    paths
        .into_iter()
        .map(|path| (path.clone(), seen(root, path)))
        .collect()
}

/// The paths of `taken` whose metadata is not what it was: they were
/// written, made or removed since. Asked after the observation that
/// follows the read.
pub fn written(root: &Path, taken: &Taken) -> BTreeSet<String> {
    taken
        .iter()
        .filter(|(path, was)| seen(root, path) != **was)
        .map(|(path, _)| path.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{take, written};
    use std::collections::BTreeSet;

    #[test]
    fn a_file_written_back_made_or_removed_is_named_and_one_left_alone_is_not()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = writfold_runtime::testdir::Dir::new("stat")?;
        let root = dir.path();
        for name in ["kept.md", "undone.md", "removed.md"] {
            std::fs::write(root.join(name), "the bytes\n")?;
        }
        let paths: Vec<String> = ["kept.md", "undone.md", "removed.md", "made.md"]
            .map(String::from)
            .to_vec();
        let taken = take(root, &paths);
        assert_eq!(written(root, &taken), BTreeSet::new());
        // Other bytes of the same length, and the first ones again.
        std::fs::write(root.join("undone.md"), "THE BYTES\n")?;
        std::fs::write(root.join("undone.md"), "the bytes\n")?;
        std::fs::remove_file(root.join("removed.md"))?;
        std::fs::write(root.join("made.md"), "new\n")?;
        let names: Vec<String> = written(root, &taken).into_iter().collect();
        assert_eq!(names, ["made.md", "removed.md", "undone.md"]);
        Ok(())
    }
}
