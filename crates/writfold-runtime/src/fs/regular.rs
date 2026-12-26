//! Reads of a file a caller names by a path: only a regular file is read, so
//! a pipe or a device is neither waited for nor read without end. It is
//! looked at before it is opened, opened without waiting, and looked at
//! again, since another may have taken the name between the two.

use rustix::fs::{Mode, OFlags};
use std::fs::{File, Metadata};
use std::io;
use std::path::Path;

/// Open the regular file `path` leads to, links followed. What is no
/// regular file is refused unopened.
pub fn open_regular_file(path: &Path) -> io::Result<File> {
    looked(&std::fs::metadata(path)?)?;
    opened(path, OFlags::empty())
}

/// [`open_regular_file`] for the file at `path` itself: a link there is
/// not followed.
pub fn open_regular_file_unlinked(path: &Path) -> io::Result<File> {
    looked(&std::fs::symlink_metadata(path)?)?;
    opened(path, OFlags::NOFOLLOW)
}

/// `path` opened without waiting, and looked at.
fn opened(path: &Path, more: OFlags) -> io::Result<File> {
    let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC | more;
    let file = File::from(rustix::fs::open(path, flags, Mode::empty())?);
    looked(&file.metadata()?)?;
    Ok(file)
}

fn looked(meta: &Metadata) -> io::Result<()> {
    if meta.is_file() {
        return Ok(());
    }
    if meta.is_dir() {
        return Err(rustix::io::Errno::ISDIR.into());
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        "not a regular file",
    ))
}

#[cfg(test)]
mod tests;
