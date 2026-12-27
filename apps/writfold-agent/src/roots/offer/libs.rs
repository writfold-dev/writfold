//! The library files a program loads from its own `PREFIX/lib` (#1112), for
//! when that folder may not be shown: each by the name the loader asks for,
//! as the program's headers say. The program is read, never run.
use std::collections::BTreeSet;
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::{Component, Path, PathBuf};
use writfold_runtime::contain::library_link;
pub use writfold_runtime::contain::named_library;

/// Libraries followed for one program, and entries read of one header table.
const OBJECTS: usize = 128;
const ENTRIES: u64 = 4096;
/// The longest name or search path read.
const TEXT: usize = 4096;

const LOAD: u64 = 1;
const DYNAMIC: u64 = 2;
const NEEDED: u64 = 1;
const STRTAB: u64 = 5;
const RPATH: u64 = 15;
const RUNPATH: u64 = 29;

/// What an ELF file says it loads, and where it says to look.
#[derive(Default)]
struct Wants {
    needed: Vec<String>,
    rpath: Option<String>,
    runpath: Option<String>,
}

/// Whether what `path` names is still only itself: not a link, or a
/// library's link to a library file beside it.
pub fn stands(path: &Path) -> bool {
    library_link(path).is_some() || std::fs::canonicalize(path).is_ok_and(|real| real == path)
}

fn bytes<const N: usize>(file: &File, at: u64) -> Option<[u8; N]> {
    let mut out = [0; N];
    file.read_exact_at(&mut out, at).ok()?;
    Some(out)
}

fn word(file: &File, at: u64) -> Option<u64> {
    bytes(file, at).map(u64::from_le_bytes)
}

fn half(file: &File, at: u64) -> Option<u16> {
    bytes(file, at).map(u16::from_le_bytes)
}

/// The zero-ended text at `at`.
fn text(file: &File, at: u64) -> Option<String> {
    let mut all = Vec::new();
    let mut chunk = [0; 64];
    while all.len() < TEXT {
        let from = at.checked_add(u64::try_from(all.len()).ok()?)?;
        let read = file.read_at(&mut chunk, from).ok()?;
        let got = chunk.get(..read)?;
        match got.iter().position(|byte| *byte == 0) {
            Some(end) => {
                all.extend_from_slice(got.get(..end)?);
                return String::from_utf8(all).ok();
            }
            None if got.is_empty() => return None,
            None => all.extend_from_slice(got),
        }
    }
    None
}

/// A piece of the file that is loaded: where in the file, at what address.
struct Segment {
    kind: u64,
    offset: u64,
    address: u64,
    size: u64,
}

/// The program headers of a 64-bit little-endian ELF file.
fn segments(file: &File) -> Option<Vec<Segment>> {
    let magic: [u8; 6] = bytes(file, 0)?;
    if magic != *b"\x7fELF\x02\x01" {
        return None;
    }
    let (table, each) = (word(file, 32)?, u64::from(half(file, 54)?));
    let count = u64::from(half(file, 56)?);
    (0..count.min(ENTRIES))
        .map(|n| {
            let at = table.checked_add(n.checked_mul(each)?)?;
            let kind = bytes(file, at).map(u32::from_le_bytes)?;
            Some(Segment {
                kind: u64::from(kind),
                offset: word(file, at.checked_add(8)?)?,
                address: word(file, at.checked_add(16)?)?,
                size: word(file, at.checked_add(32)?)?,
            })
        })
        .collect()
}

/// What `path` loads; none when it is no such ELF file.
fn wants(path: &Path) -> Option<Wants> {
    let file = File::open(path).ok()?;
    let segments = segments(&file)?;
    let mut wants = Wants::default();
    let Some(dynamic) = segments.iter().find(|s| s.kind == DYNAMIC) else {
        return Some(wants);
    };
    let entries = dynamic.size.checked_div(16)?.min(ENTRIES);
    let mut all = Vec::new();
    for n in 0..entries {
        let at = dynamic.offset.checked_add(n.checked_mul(16)?)?;
        let (tag, value) = (word(&file, at)?, word(&file, at.checked_add(8)?)?);
        if tag == 0 {
            break;
        }
        all.push((tag, value));
    }
    let strings = all.iter().find(|(tag, _)| *tag == STRTAB)?.1;
    // The table is named by its address; the loaded piece that holds it
    // says where it is in the file.
    let table = segments.iter().filter(|s| s.kind == LOAD).find_map(|s| {
        let into = strings
            .checked_sub(s.address)
            .filter(|into| *into < s.size)?;
        s.offset.checked_add(into)
    })?;
    for (tag, value) in all {
        let said = || text(&file, table.checked_add(value)?);
        match tag {
            NEEDED => wants.needed.push(said()?),
            RPATH => wants.rpath = Some(said()?),
            RUNPATH => wants.runpath = Some(said()?),
            _ => {}
        }
    }
    Some(wants)
}

/// `path` with `.` and `..` taken out.
fn plain(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => out.push(part),
        }
    }
    out
}

/// The folders under `prefix` that a search path names, for a file that
/// lies in `origin`.
fn searched(path: Option<&str>, origin: &Path, prefix: &Path) -> Vec<PathBuf> {
    let origin = origin.to_string_lossy();
    (path.unwrap_or_default().split(':'))
        .filter(|part| !part.is_empty())
        .map(|part| {
            let part = part.replace("${ORIGIN}", &origin);
            plain(Path::new(&part.replace("$ORIGIN", &origin)))
        })
        .filter(|dir| dir.is_absolute() && dir.starts_with(prefix))
        .filter(|dir| std::fs::canonicalize(dir).is_ok_and(|real| real == *dir))
        .collect()
}

/// The libraries found, and whether one that is there may not be named.
#[derive(Default)]
pub(super) struct Libraries {
    pub found: Vec<PathBuf>,
    /// Each library that may not be named, and why.
    pub refused: Vec<(PathBuf, &'static str)>,
}

/// Every library `program` loads from a folder of `prefix`, itself or
/// through another of them, by the name it is asked for. One that is a link
/// out of its folder, or no library, is refused.
pub(super) fn of(program: &Path, prefix: &Path) -> Libraries {
    let (Some(first), Some(bin)) = (wants(program), program.parent()) else {
        return Libraries::default();
    };
    let mut refused = Vec::new();
    // The program's own `rpath` holds for what its libraries load too.
    let inherited = match first.runpath {
        Some(_) => Vec::new(),
        None => searched(first.rpath.as_deref(), bin, prefix),
    };
    let mut found = BTreeSet::new();
    let mut queue = vec![(bin.to_owned(), first)];
    while let Some((origin, wants)) = queue.pop() {
        let dirs = match &wants.runpath {
            Some(path) => searched(Some(path), &origin, prefix),
            None => {
                let own = searched(wants.rpath.as_deref(), &origin, prefix);
                own.into_iter().chain(inherited.clone()).collect()
            }
        };
        for name in &wants.needed {
            if name.contains('/') || !named_library(Path::new(name)) {
                continue;
            }
            let file = dirs.iter().map(|dir| dir.join(name)).find(|f| f.is_file());
            // Not under the prefix: the system's own, or not there at all.
            let Some(file) = file else {
                continue;
            };
            if found.contains(&file) {
                continue;
            }
            let more = match wants_of(&file) {
                _ if found.len() >= OBJECTS => Err("it is past the 128 one program may name"),
                _ if !stands(&file) => Err("it is a link to no library file beside it"),
                None => Err("it does not read as a library"),
                Some(more) => Ok(more),
            };
            let more = match more {
                Ok(more) => more,
                Err(why) => {
                    refused.push((file, why));
                    continue;
                }
            };
            found.insert(file);
            queue.push(more);
        }
    }
    Libraries {
        found: found.into_iter().collect(),
        refused,
    }
}

/// A library's own wants, and the folder it lies in.
fn wants_of(file: &Path) -> Option<(PathBuf, Wants)> {
    Some((file.parent()?.to_owned(), wants(file)?))
}
