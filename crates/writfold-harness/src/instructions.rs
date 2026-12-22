//! What the host says of the instruction files it loaded (#846): each
//! file's name, whose it is, its size and digest, and the files it left
//! out with the reason. The text itself is the model's
//! ([`crate::port::Model::brief`]) and is never here. The one site shown it
//! is `model-request`, inside the request's bytes, of which it records the
//! digest; no site decides anything by it.
use std::fmt::Write as _;

/// The source name the start block is shown under.
pub const SOURCE: &str = "instructions";

/// One file loaded, whole.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct File {
    /// Its name as shown: `AGENTS.md@4f2a91c`, `~/workspace/AGENTS.md`.
    pub name: String,
    /// The operator's own file; otherwise the project's.
    pub yours: bool,
    pub bytes: u64,
    /// `sha256:` and the hex of the bytes the model was given.
    pub digest: String,
}

/// What the host found at session start, outermost file first.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Told {
    pub files: Vec<File>,
    /// Files left out: the name and why.
    pub skipped: Vec<(String, String)>,
}

impl Told {
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.skipped.is_empty()
    }

    fn bytes(&self) -> u64 {
        self.files.iter().map(|file| file.bytes).sum()
    }
}

/// A size as the block shows it: tenths of a KiB, by whole numbers only.
pub fn size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let tenths = bytes.saturating_mul(10).div_ceil(1024);
    format!("{}.{} KiB", tenths.div_euclid(10), tenths.rem_euclid(10))
}

/// A name without the version it was read at.
fn bare(name: &str) -> &str {
    name.rsplit_once('@').map_or(name, |(path, _)| path)
}

/// The digest's ends, enough to compare by eye.
fn short(digest: &str) -> String {
    let hex = digest.strip_prefix("sha256:").unwrap_or(digest);
    match (hex.get(..4), hex.get(hex.len().saturating_sub(4)..)) {
        (Some(from), Some(to)) if hex.len() > 8 => format!("sha256 {from}…{to}"),
        _ => format!("sha256 {hex}"),
    }
}

/// How a file differs from what the session was told before, if it does.
fn moved(file: &File, before: Option<&Told>) -> &'static str {
    let Some(before) = before else {
        return "";
    };
    let same = |old: &&File| bare(&old.name) == bare(&file.name);
    match before.files.iter().find(same) {
        Some(old) if old.digest == file.digest => "",
        Some(_) => " · changed since this session last ran",
        None => " · new since this session last ran",
    }
}

/// The block's rows, then its one machine row. `before` is what the same
/// session was told when it last ran.
pub fn rows(told: &Told, before: Option<&Told>) -> String {
    let mut out = String::new();
    let mut row = |text: std::fmt::Arguments<'_>| {
        // Writing to a `String` cannot fail.
        if out.write_fmt(text).is_ok() {
            out.push('\n');
        }
    };
    for file in &told.files {
        let whose = if file.yours { "yours" } else { "the project's" };
        row(format_args!(
            "{} · {whose} · {} · {}{}",
            file.name,
            size(file.bytes),
            short(&file.digest),
            moved(file, before)
        ));
    }
    for (name, why) in &told.skipped {
        row(format_args!("not loaded: {name}, because {why}"));
    }
    let gone = (before.into_iter().flat_map(|old| &old.files))
        .filter(|old| !told.files.iter().any(|f| bare(&f.name) == bare(&old.name)));
    for old in gone {
        row(format_args!(
            "no longer loaded: {}, which this session had before",
            bare(&old.name)
        ));
    }
    out.push_str(&format!(
        "# coverage=complete files={} bytes={}",
        told.files.len(),
        told.bytes()
    ));
    out
}

#[cfg(test)]
mod tests;
