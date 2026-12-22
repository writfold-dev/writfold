//! The services of the machine a sandbox must not reach. A bind mount that is
//! read-only still lets a command connect to a socket on it, and a service
//! behind one (a container engine, a session bus, a key agent) acts with its
//! own rights, outside every limit the sandbox set. So the folders where
//! services listen are replaced by empty ones, and a listening socket found
//! anywhere else is covered by the null device.
//!
//! What stays: a socket made after the sandbox started, outside the hidden
//! folders; and, for a call granted the network, whatever listens on this
//! machine's network, abstract sockets included.
use std::os::unix::fs::FileTypeExt;
use std::path::{Path, PathBuf};

/// Runtime state and other systems' drives: nothing a build reads. Tool
/// roots, trees and approved folders inside them are bound back.
const PLACES: [&str; 3] = ["/run", "/mnt", "/media"];

/// The folders replaced by empty ones, resolved; those this machine has.
pub fn hidden() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = PLACES
        .iter()
        .filter_map(|place| std::fs::canonicalize(place).ok())
        .filter(|place| place.is_dir() && place.parent().is_some())
        .collect();
    found.sort();
    found.dedup();
    found
}

/// The file that names the resolvers, when it lives in a hidden folder: a
/// call granted the network needs it to look a name up.
pub fn resolver(hidden: &[PathBuf]) -> Option<PathBuf> {
    let file = std::fs::canonicalize("/etc/resolv.conf").ok()?;
    within(&file, hidden).then_some(file)
}

/// The sockets with a path that something listens on now and the sandbox
/// would show.
pub fn listening(hidden: &[PathBuf], bound: &[PathBuf]) -> Vec<PathBuf> {
    let table = std::fs::read_to_string("/proc/net/unix").unwrap_or_default();
    let mut empty = hidden.to_vec();
    empty.push(PathBuf::from("/tmp"));
    empty.extend(std::env::var_os("HOME").map(PathBuf::from));
    let mut found: Vec<PathBuf> = paths(&table)
        .filter_map(|path| std::fs::canonicalize(path).ok())
        .filter(|path| std::fs::metadata(path).is_ok_and(|now| now.file_type().is_socket()))
        .filter(|path| within(path, bound) || !within(path, &empty))
        .collect();
    found.sort();
    found.dedup();
    found
}

fn within(path: &Path, places: &[PathBuf]) -> bool {
    places.iter().any(|place| path.starts_with(place))
}

/// The paths in the kernel's table of sockets: the eighth column, to the
/// end of the line. An abstract name starts with `@` and is not a path.
fn paths(table: &str) -> impl Iterator<Item = &str> {
    table.lines().skip(1).filter_map(|line| {
        let mut rest = line;
        for _ in 0..7 {
            rest = rest.trim_start().split_once(' ')?.1;
        }
        let path = rest.trim_start();
        path.starts_with('/').then_some(path)
    })
}

#[cfg(test)]
mod tests;
