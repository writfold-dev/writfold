//! A bundled candidate's parts (RFC 2026-11-27-outbound-remainder, slice
//! 2, #188): a PR's title and body, a document and the diagram it embeds.
//! `deliver prepare --part NAME=FILE …` files each part as
//! `parts/<name>` and records `parts` (name, digest, length, in order) in
//! `delivery.json`; the candidate's digest is the digest of the canonical
//! encoding of its parts ([`encode`]). A candidate prepared without
//! `--part` has no `parts` and is one part named `body` with exactly the
//! bytes, files and digest it always had.
//!
//! Each part is checked on its own (`checks.<part>` in a mode, else
//! `checks`): its obligations are named `<check>@<part>` and their receipts
//! bind that part's digest. Mode gates and attested names, and
//! `invocation.bound`, judge the candidate as a whole. Whether a call holds
//! the candidate's bytes for the parts a route names is decided by
//! [`writfold_core::delivery::parts::parts_match`]. Tested, not proved
//! here: the decision is the kernel's; this module reads and files bytes.
use super::candidate::{Candidate, Prepare};
use super::config::{self, BOUND, Deny, Obligation};
use super::mode::Mode;
use crate::error::{KbError, Result};
use sha2::{Digest, Sha256};
use std::path::Path;

/// The directory of a candidate that holds its parts.
pub const DIR: &str = "parts";
/// The one part of a candidate prepared without `--part`.
pub const BODY: &str = "body";
/// The first line of the canonical encoding.
pub const ENCODING: &str = "writfold-parts/1";
/// The most parts one candidate takes.
pub const MAX_PARTS: usize = 16;

/// A part name: lower-case letters, digits and `-`, at most 40 characters,
/// not starting with `-` (it names a file and a route key, so no `.` or `@`).
pub fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 40
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn sha(bytes: &[u8]) -> String {
    format!("sha256:{}", crate::index::hex(&Sha256::digest(bytes)))
}

/// The canonical encoding of parts, in order: the line `writfold-parts/1`,
/// then for each part the line `part <name length> <name> <byte length>`,
/// its bytes exactly, and one line break. Lengths are decimal byte counts,
/// so no part can be mistaken for another, and the order is part of the
/// bytes.
pub fn encode(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = format!("{ENCODING}\n").into_bytes();
    for (name, bytes) in parts {
        out.extend(format!("part {} {name} {}\n", name.len(), bytes.len()).bytes());
        out.extend_from_slice(bytes);
        out.push(b'\n');
    }
    out
}

/// One part as `delivery.json` records it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Record {
    pub name: String,
    pub digest: String,
    pub length: usize,
}

impl Record {
    pub fn of(name: &str, bytes: &[u8]) -> Self {
        Self {
            name: name.to_owned(),
            digest: sha(bytes),
            length: bytes.len(),
        }
    }
}

/// One part as the candidate directory holds it now.
#[derive(Clone, Debug)]
pub struct Held {
    pub name: String,
    pub bytes: Option<Vec<u8>>,
}

impl Held {
    /// The digest of the present bytes (`missing` when unreadable).
    pub fn digest(&self) -> String {
        self.bytes.as_deref().map_or_else(|| "missing".into(), sha)
    }
}

/// The candidate's bytes as one value: the canonical encoding of its
/// parts, or `None` when one is unreadable.
pub fn whole(held: &[Held]) -> Option<Vec<u8>> {
    let parts: Option<Vec<(&str, &[u8])>> = held
        .iter()
        .map(|h| Some((h.name.as_str(), h.bytes.as_deref()?)))
        .collect();
    Some(encode(&parts?))
}

/// `<candidate dir>/parts/<name>`.
pub fn path(dir: &str, name: &str) -> String {
    format!("{dir}/{DIR}/{name}")
}

/// The obligations of a bundled candidate: each part's checks (named
/// `<check>@<part>`, scoped to the part), then the candidate's own gates,
/// attested names and `invocation.bound`.
pub fn obligations(mode: &Mode, deny: &Deny, c: &Candidate) -> Vec<Obligation> {
    let mut out = Vec::new();
    for held in &c.parts {
        let own = Mode {
            checks: mode
                .checks_of(&held.name)
                .iter()
                .filter(|x| *x != BOUND)
                .cloned()
                .collect(),
            gates: Vec::new(),
            attest: Vec::new(),
            ..mode.clone()
        };
        out.extend(
            config::obligations(&own, deny)
                .into_iter()
                .map(|o| Obligation {
                    name: format!("{}@{}", o.name, held.name),
                    part: Some(held.name.clone()),
                    ..o
                }),
        );
    }
    let whole = config::obligations(mode, deny);
    out.extend(
        whole
            .into_iter()
            .filter(|o| !mode.checks.contains(&o.name) || o.name == BOUND),
    );
    out
}

/// What a bundled `deliver prepare` files.
pub(super) struct Filed {
    /// The files of the candidate directory, one per part.
    pub files: Vec<(String, Vec<u8>)>,
    /// The candidate's digest.
    pub digest: String,
    /// The size the manifest records.
    pub size: usize,
    /// Each part's record.
    pub records: Vec<Record>,
}

/// Read a bundled `deliver prepare`'s parts: the files of the candidate
/// directory (one per part), the candidate's digest, the size the manifest
/// records and each part's record. Refuses a name that is not a part name
/// or is repeated, more than [`MAX_PARTS`], a part that is not non-empty
/// UTF-8 text, a rendering other than verbatim and `--from` beside `--part`.
pub(super) fn read(cwd: &Path, p: &Prepare, rendering: &str) -> Result<Filed> {
    if p.from.as_os_str() != "" {
        return Err(KbError::Usage(
            "--from and --part do not go together: name every part with --part NAME=FILE".into(),
        ));
    }
    if rendering != super::render::VERBATIM {
        return Err(KbError::Refused(format!(
            "a candidate with parts takes a verbatim mode; this mode renders {rendering}"
        )));
    }
    if p.parts.len() > MAX_PARTS {
        return Err(KbError::Usage(format!("at most {MAX_PARTS} parts")));
    }
    let mut read: Vec<(&str, Vec<u8>)> = Vec::new();
    for (name, file) in &p.parts {
        if !is_name(name) || read.iter().any(|(n, _)| n == name) {
            return Err(KbError::Usage(format!(
                "--part {name}: a part name is new and [a-z0-9-], at most 40 characters"
            )));
        }
        let bytes = super::read::read_from(cwd, file).map_err(|e| {
            KbError::Usage(e.to_string().replace("--from", &format!("--part {name}")))
        })?;
        if !super::candidate::text_ok(&bytes) {
            return Err(KbError::Usage(format!(
                "--part {name} must be a non-empty UTF-8 text file of at most 1048576 bytes"
            )));
        }
        read.push((name, bytes));
    }
    let listed: Vec<(&str, &[u8])> = read.iter().map(|(n, b)| (*n, b.as_slice())).collect();
    let whole = encode(&listed);
    let records = read.iter().map(|(n, b)| Record::of(n, b)).collect();
    let files = (read.iter())
        .map(|(n, b)| (format!("{DIR}/{n}"), b.clone()))
        .collect();
    Ok(Filed {
        files,
        digest: sha(&whole),
        size: whole.len(),
        records,
    })
}
