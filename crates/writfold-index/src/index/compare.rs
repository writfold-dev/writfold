//! The files of a work tree against the digests an index holds of them:
//! what a takeover of a sibling's index and a hook's view of it (#1357)
//! read, since two work trees can differ where no pin shows it.
use super::build::digest;
use super::input;
use crate::error::Result;
use rusqlite::Connection;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The threads that read the KB's files, at most.
const READERS: usize = 8;

/// The digest an index holds for each path it has.
pub type Held = BTreeMap<String, Vec<u8>>;

/// The rows of the `files` table on `conn`, whatever a view puts in front
/// of it.
pub fn held(conn: &Connection) -> Result<Held> {
    let mut statement = conn.prepare("SELECT path, sha256 FROM main.files")?;
    let rows = statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<Held>>()?)
}

/// The paths whose bytes in the work tree at `root` are not what `held`
/// has a digest of, the paths that are only on one side included. A file
/// that cannot be read is always among them. `None` when `late` said so
/// before every file was read.
pub fn differing(
    held: &Held,
    root: &Path,
    paths: &[String],
    late: &(dyn Fn() -> bool + Sync),
) -> Option<BTreeSet<String>> {
    let readers = std::thread::available_parallelism().map_or(1, |n| n.get().min(READERS));
    let part = paths.len().div_ceil(readers).max(1);
    let read = std::thread::scope(|scope| {
        let parts: Vec<_> = paths
            .chunks(part)
            .map(|part| scope.spawn(move || apart(held, root, part, late)))
            .collect();
        parts
            .into_iter()
            .map(|part| {
                part.join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect::<Option<Vec<_>>>()
    })?;
    let mut differ: BTreeSet<String> = read.into_iter().flatten().collect();
    let listed: BTreeSet<&String> = paths.iter().collect();
    differ.extend(held.keys().filter(|p| !listed.contains(p)).cloned());
    Some(differ)
}

/// Those of `part` whose bytes are others than `held` says.
fn apart(
    held: &Held,
    root: &Path,
    part: &[String],
    late: &dyn Fn() -> bool,
) -> Option<Vec<String>> {
    let mut differ = Vec::new();
    for path in part {
        if late() {
            return None;
        }
        let same = match (input(root, path.clone()), held.get(path)) {
            (None, None) => true,
            (Some(file), Some(stored)) => file.bytes.is_ok() && digest(&file.bytes) == *stored,
            _ => false,
        };
        if !same {
            differ.push(path.clone());
        }
    }
    Some(differ)
}
