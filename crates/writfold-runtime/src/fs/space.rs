//! How much room a file system has left.
use std::path::Path;

/// The bytes a process without privileges can still write in the file
/// system that holds `dir`.
pub fn free_bytes(dir: &Path) -> std::io::Result<u64> {
    let at = rustix::fs::statvfs(dir)?;
    Ok(at.f_bavail.saturating_mul(at.f_frsize))
}
