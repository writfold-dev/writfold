//! What a session saw, kept so that a resumed one does not look again. A
//! place is its path, `p` when protected, each Git directory, and an end.
use super::Place;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io;
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::path::{Path, PathBuf};

pub(super) fn write(record: &Path, places: &BTreeMap<PathBuf, Place>) -> io::Result<()> {
    let mut out = Vec::new();
    for (path, place) in places {
        out.extend_from_slice(path.as_os_str().as_bytes());
        out.extend_from_slice(if place.protected { b"\0p" } else { b"\0-" });
        for (device, inode, born) in &place.kept {
            out.extend_from_slice(format!("\0{device}:{inode}:{born}").as_bytes());
        }
        out.extend_from_slice(b"\0\n\0");
    }
    if let Some(folder) = record.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let next = super::contained::beside(record, "next");
    std::fs::write(&next, out)?;
    std::fs::rename(next, record)
}

pub(super) fn read(record: &Path) -> io::Result<Option<BTreeMap<PathBuf, Place>>> {
    let bytes = match std::fs::read(record) {
        Ok(bytes) => bytes,
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(why) => return Err(why),
    };
    let mut places = BTreeMap::new();
    let mut fields = bytes.split(|byte| *byte == 0);
    while let Some(path) = fields.next().filter(|path| !path.is_empty()) {
        let protected = fields.next() == Some(b"p");
        let kept = fields
            .by_ref()
            .take_while(|field| *field != b"\n")
            .filter_map(|field| {
                let mut parts = std::str::from_utf8(field).ok()?.split(':');
                let device = parts.next()?.parse().ok()?;
                let inode = parts.next()?.parse().ok()?;
                Some((device, inode, parts.next()?.parse().ok()?))
            })
            .collect();
        let path = PathBuf::from(OsString::from_vec(path.to_vec()));
        places.insert(path, Place { kept, protected });
    }
    Ok(Some(places))
}
