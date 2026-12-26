//! Gate inputs (#116, `docs/rfcs/2026-12-04-gate-inputs.md`): a mechanical
//! or observed gate may declare the configuration files and directories
//! its checker reads beside its definition (`inputs = ["vale.ini",
//! "styles/"]`, relative to the definition's directory, what `{gate}`
//! expands to; a trailing `/` names a directory, whose whole tree is
//! bound). When the definition is read, every member file is listed and
//! hashed, and the inventory (each member's path and digest) enters the
//! definition digest: a changed, added, removed or renamed member makes
//! every receipt, statement, cover row and delivery receipt made under the
//! earlier definition stale.
//!
//! Whether the inventory read whole is the kernel's
//! ([`writfold_core::gate::input::whole`]): a declared input that is
//! missing, not the kind written, unlistable or past the caps, and a
//! member that is a symbolic link, not a regular file or unreadable, leaves
//! it unbound, and the definition is refused (`file.unreadable`), so its
//! gate is never met and nothing is run or recorded under it. After the
//! command exits, `gate run` and `deliver check` read the inputs again;
//! inputs that did not hold make the outcome unknown
//! ([`writfold_core::gate::input::held`], `outcome`). The checker is handed
//! nothing: a bound inventory says what was read before and after the run,
//! not what the checker read. Listing, hashing and the canonical lines are
//! tested IO here.
use crate::defs::{Check, Field};
use sha2::{Digest, Sha256};
use std::path::Path;
use writfold_core::gate::input;

/// At most this many declared inputs.
pub const MAX_INPUTS: usize = 16;
/// At most this many member files over all inputs (as for a Vale tree).
pub const MAX_FILES: usize = crate::deliver::vale_tree::MAX_FILES;
/// At most this many bytes over all inputs.
pub const MAX_BYTES: u64 = crate::deliver::vale_tree::MAX_BYTES;

/// One declared input as bound: as written, and every member file as
/// (path inside the definition's directory, `sha256:<hex>`), sorted.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Input {
    pub path: String,
    pub members: Vec<(String, String)>,
}

/// One declared input as read now: whether it was listed, each member with
/// its digest when it read, and why the first thing that did not read did
/// not.
#[derive(Debug, Default)]
pub struct Read {
    pub listed: bool,
    pub members: Vec<(String, Option<String>)>,
    pub why: Option<String>,
}

/// What the files read so far count, against the caps.
#[derive(Default)]
struct Budget {
    files: usize,
    bytes: u64,
}

impl Budget {
    fn take(&mut self, len: u64) -> bool {
        self.files = self.files.saturating_add(1);
        self.bytes = self.bytes.saturating_add(len);
        self.files <= MAX_FILES && self.bytes <= MAX_BYTES
    }
}

fn len(bytes: &[u8]) -> u64 {
    u64::try_from(bytes.len()).unwrap_or(u64::MAX)
}

fn sha(bytes: &[u8]) -> String {
    format!("sha256:{}", crate::index::hex(&Sha256::digest(bytes)))
}

/// A declared entry's form: a relative path inside the directory, with an
/// optional trailing `/` for a directory.
pub fn well_formed(entry: &str) -> bool {
    super::places::contained(entry.strip_suffix('/').unwrap_or(entry))
}

/// Read one declared input under `dir`.
fn read_one(dir: &Path, entry: &str, budget: &mut Budget) -> Read {
    let mut read = Read::default();
    match entry.strip_suffix('/') {
        Some(sub) => {
            let base = dir.join(sub);
            let real = std::fs::symlink_metadata(&base);
            if !real.as_ref().is_ok_and(|m| m.is_dir()) {
                read.why = Some(format!("{entry} is not a directory beside the definition"));
                return read;
            }
            read.listed = walk(&base, sub, &mut read, budget);
        }
        None => {
            let file = super::places::resolve(dir, entry);
            let bytes = file.and_then(|real| crate::files::whole(real).map_err(|e| e.to_string()));
            match bytes {
                Ok(b) if budget.take(len(&b)) => {
                    read.listed = true;
                    read.members.push((entry.to_owned(), Some(sha(&b))));
                }
                Ok(_) => read.why = Some(past_caps()),
                Err(why) => read.why = Some(format!("{entry}: {why}")),
            }
        }
    }
    read
}

fn past_caps() -> String {
    format!("the inputs hold more than {MAX_FILES} files or {MAX_BYTES} bytes")
}

/// List `base` (shown as `rel`) into `read`: false when the listing itself
/// did not complete. A member that does not read is kept, unread.
fn walk(base: &Path, rel: &str, read: &mut Read, budget: &mut Budget) -> bool {
    let entries = match std::fs::read_dir(base) {
        Ok(entries) => entries,
        Err(e) => {
            read.why.get_or_insert(format!("{rel}/: {e}"));
            return false;
        }
    };
    let mut names = Vec::new();
    for entry in entries {
        match entry {
            Ok(entry) => names.push(entry),
            Err(e) => {
                read.why.get_or_insert(format!("{rel}/: {e}"));
                return false;
            }
        }
    }
    names.sort_by_key(std::fs::DirEntry::file_name);
    for entry in names {
        let path = format!("{rel}/{}", entry.file_name().to_string_lossy());
        let kind = entry.file_type();
        if kind.as_ref().is_ok_and(std::fs::FileType::is_dir) {
            if !walk(&entry.path(), &path, read, budget) {
                return false;
            }
            continue;
        }
        let bytes = match kind {
            Ok(k) if k.is_symlink() => Err("is a symbolic link".to_owned()),
            Ok(k) if !k.is_file() => Err("is not a regular file".to_owned()),
            Ok(_) => crate::files::whole(entry.path()).map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        match bytes {
            Ok(b) if !budget.take(len(&b)) => {
                read.why.get_or_insert(past_caps());
                return false;
            }
            Ok(b) => read.members.push((path, Some(sha(&b)))),
            Err(why) => {
                read.why.get_or_insert(format!("{path} {why}"));
                read.members.push((path, None));
            }
        }
    }
    true
}

/// Read every declared input under `dir`, in the order given.
pub fn read(dir: &Path, entries: &[String]) -> Vec<Read> {
    let mut budget = Budget::default();
    (entries.iter())
        .map(|e| read_one(dir, e, &mut budget))
        .collect()
}

/// Whether the reads are whole ([`input::whole`]).
pub fn whole(reads: &[Read]) -> bool {
    let listed: Vec<bool> = reads.iter().map(|r| r.listed).collect();
    let members: Vec<bool> = (reads.iter())
        .flat_map(|r| r.members.iter().map(|(_, d)| d.is_some()))
        .collect();
    input::whole(&listed, &members)
}

/// The inventory of whole reads, or the first reason one did not read.
pub fn bind(entries: &[String], reads: Vec<Read>) -> Result<Vec<Input>, (usize, String)> {
    if !whole(&reads) {
        let at = reads.iter().position(|r| r.why.is_some()).unwrap_or(0);
        let why = (reads.get(at).and_then(|r| r.why.clone()))
            .unwrap_or_else(|| "an input did not read".to_owned());
        return Err((at, why));
    }
    let inputs = (entries.iter().zip(reads)).map(|(path, r)| Input {
        path: path.clone(),
        members: (r.members.into_iter())
            .map(|(p, d)| (p, d.unwrap_or_default()))
            .collect(),
    });
    Ok(inputs.collect())
}

/// `inputs`: on a mechanical or observed gate only; a non-empty list of
/// distinct relative paths, kept sorted, each read whole under `dir`.
pub fn check(c: &mut Check<'_>, class: &str, dir: &Path) -> Option<Vec<Input>> {
    if !matches!(class, "mechanical" | "observed") {
        let why = "`inputs` is for mechanical and observed gates: only a command reads them".into();
        return (!c.not_here("inputs", why, "only a command gate takes it")).then(Vec::new);
    }
    let list = match c.list("inputs") {
        Field::Absent => return Some(Vec::new()),
        Field::Bad => return None,
        Field::Got(list) => list,
    };
    let mut ok = true;
    if list.value.is_empty() || list.value.len() > MAX_INPUTS {
        let why =
            format!("`inputs` names 1 to {MAX_INPUTS} paths; remove the line to declare none");
        c.error("key.range", Some(list.span), why)
            .label("empty or too many");
        ok = false;
    }
    for (n, entry) in list.value.iter().enumerate() {
        if !well_formed(entry.str()) {
            let why = format!(
                "input {:?} must be a relative path inside the definition's directory (a trailing / names a directory)",
                entry.str()
            );
            c.error("value.form", Some(entry.span), why)
                .label("not a path beside the definition");
            ok = false;
        } else if list.value[..n].iter().any(|o| o.str() == entry.str()) {
            let why = format!("inputs names {:?} twice", entry.str());
            c.error("value.twice", Some(entry.span), why)
                .label("repeated");
            ok = false;
        }
    }
    if !ok {
        return None;
    }
    let mut written: Vec<_> = list.value;
    written.sort_by(|a, b| a.str().cmp(b.str()));
    let entries: Vec<String> = written.iter().map(|t| t.str().to_owned()).collect();
    match bind(&entries, read(dir, &entries)) {
        Ok(inputs) => Some(inputs),
        Err((at, why)) => {
            let span = written.get(at).map(|t| t.span);
            let why = format!(
                "input {why}: inputs that do not all read bind nothing, so this gate is never met here"
            );
            let d = c.error("file.unreadable", span, why);
            d.label("does not read whole");
            d.help("restore the file, or remove it from `inputs`".into());
            None
        }
    }
}

/// The definition digest's lines: only when declared, so a definition
/// without inputs keeps the digest it always had. The declared selection,
/// then one line per member with its digest.
pub fn canonical(inputs: &[Input]) -> String {
    if inputs.is_empty() {
        return String::new();
    }
    let paths: Vec<&str> = inputs.iter().map(|i| i.path.as_str()).collect();
    let mut out = format!(
        "inputs={}\n",
        serde_json::to_string(&paths).unwrap_or_default()
    );
    for i in inputs {
        for (path, digest) in &i.members {
            out.push_str(&format!("input={} {path} {digest}\n", i.path));
        }
    }
    out
}

/// Whether the inputs bound when the definition was read still hold now
/// ([`input::held`]): `None` when they do, else what moved, for the note.
pub fn moved(dir: &Path, inputs: &[Input]) -> Option<String> {
    if inputs.is_empty() {
        return None;
    }
    let entries: Vec<String> = inputs.iter().map(|i| i.path.clone()).collect();
    let reads = read(dir, &entries);
    let whole_after = whole(&reads);
    let bytes = |s: &str| s.as_bytes().to_vec();
    let before = inputs.iter().flat_map(|i| i.members.iter());
    let (paths, digests): (Vec<_>, Vec<_>) = before.map(|(p, d)| (bytes(p), bytes(d))).unzip();
    let after = reads.iter().flat_map(|r| r.members.iter());
    let (paths_after, digests_after): (Vec<_>, Vec<_>) = after
        .map(|(p, d)| (bytes(p), bytes(d.as_deref().unwrap_or_default())))
        .unzip();
    if input::held(&paths, &digests, &paths_after, &digests_after, whole_after) {
        return None;
    }
    let first = (reads.iter())
        .find_map(|r| r.why.clone())
        .unwrap_or_else(|| "a member was added, removed or edited".to_owned());
    Some(format!(
        "an input changed while the command ran ({first}): the outcome is unknown"
    ))
}

#[cfg(test)]
#[path = "inputs_tests.rs"]
mod tests;
