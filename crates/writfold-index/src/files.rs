//! How this crate reads a file (#1568). A plain read of a pipe or a device
//! waits, or never ends, so every read here takes only a regular file. The
//! quality gate admits a plain read of the standard library in this module
//! only (rule `plain-read`).
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

/// The regular file `path` leads to, opened; the caller bounds what it reads.
pub fn open(path: impl AsRef<Path>) -> io::Result<File> {
    writfold_runtime::fs::open_regular_file(path.as_ref())
}

/// A record, a definition or a pointer, to be parsed: at most 16 MiB.
pub fn bytes(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    writfold_runtime::fs::read_file(path.as_ref())
}

/// [`bytes`] as text.
pub fn text(path: impl AsRef<Path>) -> io::Result<String> {
    writfold_runtime::fs::read_file_to_string(path.as_ref())
}

/// A file that is hashed, compared or passed on as it is, and so has no
/// bound of its own: all of it.
pub fn whole(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    let mut read = Vec::new();
    open(path)?.read_to_end(&mut read)?;
    Ok(read)
}

/// [`whole`] as text, for one that may outgrow the bound of [`text`].
pub fn whole_text(path: impl AsRef<Path>) -> io::Result<String> {
    String::from_utf8(whole(path)?)
        .map_err(|why| io::Error::new(io::ErrorKind::InvalidData, why.utf8_error()))
}

/// Push what was written to the file or the directory `path` to the disk.
pub fn synced(path: impl AsRef<Path>) -> io::Result<()> {
    File::open(path)?.sync_all()
}
