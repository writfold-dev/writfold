//! Reads of a file a caller names by a path: only a regular file is read, so
//! a pipe or a device is neither waited for nor read without end. It is
//! looked at before it is opened, opened without waiting, and looked at
//! again, since another may have taken the name between the two.

use super::{FsError, PinnedFile, ReadExtent};
use rustix::fs::{CWD, Mode, OFlags};
use std::fs::{File, Metadata};
use std::io;
use std::path::Path;
use writfold_domain::ByteCount;

/// The most a definition, a harness file or an instructions file is read.
const MOST: u64 = 16 << 20;

/// The bytes of the regular file `path` leads to: the links are followed
/// first, and the file they lead to is read by the bounded reader, whole or
/// not at all. A file of `/proc`, whose size reads 0, is reported as changed.
pub fn read_file(path: &Path) -> io::Result<Vec<u8>> {
    // Looked at through the name as given: what a link into `/proc` leads
    // to, a pipe, has no name to resolve.
    looked(&std::fs::metadata(path)?)?;
    read_looked_at(path).map_err(gone_is_a_change)
}

/// Whether a read failed because the file moved under it, so that a later
/// read may not.
pub fn changed_while_read(why: &io::Error) -> bool {
    let inner = why.get_ref().and_then(|why| why.downcast_ref::<FsError>());
    matches!(inner, Some(FsError::ChangedSource))
}

/// What was there when it was looked at and is not found now has changed,
/// and is not absent.
fn gone_is_a_change(why: io::Error) -> io::Error {
    let inner = why.get_ref().and_then(|why| why.downcast_ref::<FsError>());
    match why.kind() == io::ErrorKind::NotFound || matches!(inner, Some(FsError::Missing)) {
        true => io::Error::other(FsError::ChangedSource),
        false => why,
    }
}

fn read_looked_at(path: &Path) -> io::Result<Vec<u8>> {
    let real = std::fs::canonicalize(path)?;
    looked(&std::fs::metadata(&real)?)?;
    let (Some(parent), Some(name)) = (real.parent(), real.file_name()) else {
        return Err(rustix::io::Errno::ISDIR.into());
    };
    // Only named, not listed: a folder that may be passed through is enough.
    let flags = OFlags::PATH | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let pinned = PinnedFile {
        parent: rustix::fs::openat(CWD, parent, flags, Mode::empty())?,
        name: name.to_owned(),
    };
    let limit = ByteCount::new(MOST).map_err(io::Error::other)?;
    let read = pinned.read(limit).map_err(io::Error::other)?;
    match read.extent() {
        ReadExtent::Complete => Ok(read.into_bytes()),
        ReadExtent::Truncated { .. } => Err(io::Error::new(
            io::ErrorKind::FileTooLarge,
            "larger than 16 MiB",
        )),
    }
}

/// [`read_file`] as text.
pub fn read_file_to_string(path: &Path) -> io::Result<String> {
    String::from_utf8(read_file(path)?)
        .map_err(|why| io::Error::new(io::ErrorKind::InvalidData, why.utf8_error()))
}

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
