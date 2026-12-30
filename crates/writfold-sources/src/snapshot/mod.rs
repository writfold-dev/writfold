//! The snapshot record (`writfold-snapshot/1`), its confirmation records
//! (`<file>.<time>.snapshot.json`), and the crawl border codecs (owed list,
//! `writfold-crawl-report/2`, `writfold-crawl-check/1`). One type, every
//! writer. Tested, not proved.
pub mod check;
pub mod owed;
pub mod report;

pub use check::{CHECK_SCHEMA, CheckCounts, CheckMeta, CheckReport};
pub use owed::{Key, OwedList};
pub use report::{
    FindingRow, LeftRow, OutcomeRow, REPORT_SCHEMA, Report, ReportMeta, outcome_of, outcome_word,
    parse_report_name, report_name, stop_of, stop_word, verdict_of, verdict_word,
};

use serde::Deserialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::CodecError;

pub const SCHEMA: &str = "writfold-snapshot/1";
/// The provenance file of `<file>` is `<file>.snapshot.json`.
pub const SUFFIX: &str = ".snapshot.json";

/// SHA-256 of `bytes`, lower-case hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(64);
    for b in Sha256::digest(bytes) {
        out.extend(char::from_digit(u32::from(b >> 4), 16));
        out.extend(char::from_digit(u32::from(b & 15), 16));
    }
    out
}

/// Whether `text` is 64 lower-case hex digits.
pub fn is_sha256_hex(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Whether `name` is a single bare filename with no directory separator.
pub fn is_bare_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['/', '\\'])
}

/// Whether `text` is a valid source kind word (`a-z 0-9 . _ -`, not leading punctuation).
pub fn is_kind_word(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
        && !text.starts_with(['.', '-', '_'])
}

/// Whether `(source, locator)` holds nothing a record may never hold:
/// no whitespace or control characters, no userinfo in a URI authority, and
/// a valid HTTP(S) URL for `web` or `http(s)://` locators.
pub fn locator_bare(source: &str, locator: &str) -> bool {
    if !is_kind_word(source)
        || locator.is_empty()
        || locator.chars().any(|c| c.is_whitespace() || c.is_control())
        || crate::url::has_userinfo(locator)
    {
        return false;
    }
    let http = locator
        .get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case("http://"))
        || locator
            .get(..8)
            .is_some_and(|p| p.eq_ignore_ascii_case("https://"));
    if source == "web" || http {
        crate::url::key(locator).is_ok()
    } else {
        true
    }
}

/// A path segment: lower-case letters and digits, runs of anything else as
/// one `-`, at most 40 characters.
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c.is_ascii_alphanumeric() {
            true => out.push(c.to_ascii_lowercase()),
            false if !out.ends_with('-') => out.push('-'),
            false => {}
        }
    }
    let out = out.trim_matches('-');
    out.get(..40).unwrap_or(out).trim_matches('-').to_owned()
}

/// Where a copied file goes:
/// `snapshots/<date>-<source>-<locator slug>-<8 hex of its SHA-256>/<name>`.
/// `taken` is the record's time; its first ten characters are the date.
pub fn layout(taken: &str, source: &str, locator: &str, name: &str, sha: &str) -> String {
    let date = taken.get(..10).unwrap_or(taken);
    let locator = locator.split_once("://").map_or(locator, |(_, r)| r);
    format!(
        "snapshots/{date}-{}-{}-{}/{name}",
        slug(source),
        slug(locator),
        sha.get(..8).unwrap_or(sha)
    )
}

/// Build the confirmation record filename `<file>.<compact>.snapshot.json` (#1618).
pub fn confirmation_name(file: &str, taken: &str) -> Option<String> {
    if !is_bare_name(file) {
        return None;
    }
    let compact = crate::instant::compact_of(taken)?;
    Some(format!("{file}.{compact}{SUFFIX}"))
}

/// How a `.snapshot.json` filename relates to the copy beside it (#1618).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecordFile<'a> {
    /// `<file>.snapshot.json`
    First(&'a str),
    /// `<file>.<compact UTC>.snapshot.json`
    Confirmation {
        file: &'a str,
        stamp: &'a str,
        taken: i64,
    },
}

impl<'a> RecordFile<'a> {
    /// The bare name of the copy file this record stands beside.
    pub fn file(self) -> &'a str {
        match self {
            RecordFile::First(file) => file,
            RecordFile::Confirmation { file, .. } => file,
        }
    }

    pub fn is_confirmation(self) -> bool {
        matches!(self, RecordFile::Confirmation { .. })
    }
}

/// Parse a bare `.snapshot.json` filename into its copy filename and optional
/// confirmation timestamp. Returns `None` if `name` is not a bare `.snapshot.json`
/// filename.
pub fn parse_record_name(name: &str) -> Option<RecordFile<'_>> {
    if !is_bare_name(name) {
        return None;
    }
    let stem = name.strip_suffix(SUFFIX)?;
    if !is_bare_name(stem) {
        return None;
    }
    if let Some((file, stamp)) = stem.rsplit_once('.')
        && is_bare_name(file)
        && let Some(taken) = crate::instant::parse_compact(stamp)
    {
        return Some(RecordFile::Confirmation { file, stamp, taken });
    }
    Some(RecordFile::First(stem))
}

/// How the bytes were obtained, when a tool fetched them.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq)]
pub struct Fetch {
    #[serde(default)]
    pub media_type: Option<String>,
    #[serde(default)]
    pub etag: Option<String>,
    #[serde(default)]
    pub last_modified: Option<String>,
    /// `"not-modified"` (304) or `"same-bytes"` (200 with same digest) (#1618).
    #[serde(default)]
    pub confirmed: Option<String>,
}

fn valid_confirmed(fetch: Option<&Fetch>) -> bool {
    match fetch.and_then(|f| f.confirmed.as_deref()) {
        None => true,
        Some("not-modified" | "same-bytes") => true,
        Some(_) => false,
    }
}

/// A provenance record. `by` and `fetch` are absent when a person handed
/// the bytes over.
#[tauten::persisted]
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct Snapshot {
    schema: String,
    pub file: String,
    pub sha256: String,
    pub bytes: u64,
    pub source: String,
    pub locator: String,
    #[serde(default)]
    pub revision: Option<String>,
    pub status: String,
    pub taken: String,
    #[serde(default)]
    pub run: Option<String>,
    #[serde(default, rename = "for")]
    pub item: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub by: Option<String>,
    #[serde(default)]
    pub fetch: Option<Fetch>,
    #[serde(default)]
    pub tool: Option<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StrictFetch {
    #[serde(default)]
    media_type: Option<String>,
    #[serde(default)]
    etag: Option<String>,
    #[serde(default)]
    last_modified: Option<String>,
    #[serde(default)]
    confirmed: Option<String>,
}

#[tauten::persisted]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StrictSnapshot {
    schema: String,
    file: String,
    sha256: String,
    bytes: u64,
    source: String,
    locator: String,
    #[serde(default)]
    revision: Option<String>,
    status: String,
    taken: String,
    #[serde(default)]
    run: Option<String>,
    #[serde(default, rename = "for")]
    item: Option<String>,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    by: Option<String>,
    #[serde(default)]
    fetch: Option<StrictFetch>,
    #[serde(default)]
    tool: Option<Value>,
}

impl Snapshot {
    /// A record with the required fields; the optional ones are `None`.
    pub fn new(
        file: &str,
        sha256: &str,
        bytes: u64,
        source: &str,
        locator: &str,
        taken: &str,
    ) -> Self {
        Self {
            schema: SCHEMA.to_owned(),
            file: file.to_owned(),
            sha256: sha256.to_owned(),
            bytes,
            source: source.to_owned(),
            locator: locator.to_owned(),
            revision: None,
            status: "ok".to_owned(),
            taken: taken.to_owned(),
            run: None,
            item: None,
            note: None,
            by: None,
            fetch: None,
            tool: None,
        }
    }

    /// The provenance file's bytes: two-space JSON with sorted keys ending
    /// in a line break. Absent optional keys `revision`, `run`, `for` and
    /// `note` read `null`; `by`, `fetch` and `tool` are left out when absent.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut value = json!({
            "schema": self.schema, "file": self.file, "sha256": self.sha256,
            "bytes": self.bytes, "source": self.source, "locator": self.locator,
            "revision": self.revision, "status": self.status, "taken": self.taken,
            "run": self.run, "for": self.item, "note": self.note,
        });
        if let Some(map) = value.as_object_mut() {
            if let Some(by) = &self.by {
                map.insert("by".into(), json!(by));
            }
            if let Some(fetch) = &self.fetch {
                let mut f = Map::new();
                for (k, v) in [
                    ("confirmed", &fetch.confirmed),
                    ("etag", &fetch.etag),
                    ("last_modified", &fetch.last_modified),
                    ("media_type", &fetch.media_type),
                ] {
                    if let Some(v) = v {
                        f.insert(k.into(), json!(v));
                    }
                }
                map.insert("fetch".into(), Value::Object(f));
            }
            if let Some(tool) = &self.tool {
                map.insert("tool".into(), tool.clone());
            }
        }
        let mut out = serde_json::to_vec_pretty(&value).unwrap_or_default();
        out.push(b'\n');
        out
    }

    /// A record from its file's bytes; `None` unless it is a complete
    /// `writfold-snapshot/1`. Ignores unknown top-level keys (tolerant reader).
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let s: Self = serde_json::from_slice(bytes).ok()?;
        (s.schema == SCHEMA && valid_confirmed(s.fetch.as_ref())).then_some(s)
    }

    /// Strict parse for `kb snapshots check`: refuses any unknown key outside
    /// `tool`, any unknown key in `fetch`, a non-object `tool`, or an invalid
    /// `confirmed` value.
    pub fn parse_strict(bytes: &[u8]) -> Result<Self, CodecError> {
        let raw: Value = serde_json::from_slice(bytes)
            .map_err(|e| CodecError::malformed(format!("snapshot record: {e}")))?;
        if let Some(tool) = raw.get("tool")
            && !tool.is_object()
        {
            return Err(CodecError::malformed(
                "snapshot record: `tool` must be a JSON object",
            ));
        }
        let s: StrictSnapshot = serde_json::from_value(raw)
            .map_err(|e| CodecError::malformed(format!("snapshot record: {e}")))?;
        if s.schema != SCHEMA {
            return Err(CodecError::malformed("snapshot record: another schema"));
        }
        let fetch = s.fetch.map(|f| Fetch {
            media_type: f.media_type,
            etag: f.etag,
            last_modified: f.last_modified,
            confirmed: f.confirmed,
        });
        if !valid_confirmed(fetch.as_ref()) {
            return Err(CodecError::malformed(
                "snapshot record: fetch.confirmed must be `not-modified` or `same-bytes`",
            ));
        }
        Ok(Self {
            schema: s.schema,
            file: s.file,
            sha256: s.sha256,
            bytes: s.bytes,
            source: s.source,
            locator: s.locator,
            revision: s.revision,
            status: s.status,
            taken: s.taken,
            run: s.run,
            item: s.item,
            note: s.note,
            by: s.by,
            fetch,
            tool: s.tool,
        })
    }

    /// Whether a reader at `now` takes this record, found beside the file
    /// named `beside`. `file` must be that bare name: it is joined to the
    /// record's folder, so it names nothing else.
    pub fn taken_beside(&self, beside: &str, now: i64) -> Result<(), NotTaken> {
        if !is_bare_name(beside) || self.file != beside {
            return Err(NotTaken::OtherFile);
        }
        match crate::instant::parse(&self.taken) {
            Some(taken) if taken > now => Err(NotTaken::Ahead),
            _ => Ok(()),
        }
    }

    /// Validate this record against its own filename (`<file>.snapshot.json` or
    /// `<file>.<time>.snapshot.json`) and clock `now` (#1618). Returns its
    /// parsed `taken` instant when valid.
    pub fn taken_for_record(&self, record_name: &str, now: i64) -> Result<i64, NotTaken> {
        let parsed = parse_record_name(record_name).ok_or(NotTaken::OtherFile)?;
        if self.file != parsed.file() {
            return Err(NotTaken::OtherFile);
        }
        let taken = crate::instant::parse(&self.taken).ok_or(NotTaken::OtherFile)?;
        if let RecordFile::Confirmation {
            taken: name_taken, ..
        } = parsed
            && taken != name_taken
        {
            return Err(NotTaken::OtherFile);
        }
        if taken > now {
            return Err(NotTaken::Ahead);
        }
        Ok(taken)
    }
}

/// Why a reader does not take a record.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NotTaken {
    /// Its `file` is not the name of the file it stands beside (or a
    /// confirmation's filename time disagrees with `taken`).
    OtherFile,
    /// A symbolic link is on the way to it or to its file.
    Linked,
    /// Its `taken` is after the reader's clock, so its age would never
    /// pass a lifetime.
    Ahead,
}

impl NotTaken {
    /// The reason, as an answer says it.
    pub fn why(self) -> &'static str {
        match self {
            NotTaken::OtherFile => "its `file` is not the name of the file it stands beside",
            NotTaken::Linked => "a symbolic link is on the way to it",
            NotTaken::Ahead => "the record's time is after this machine's clock",
        }
    }
}

/// The `sha256` a provenance file names. It reads only `schema` and
/// `sha256`, so an older reader accepts every record a newer writer makes.
pub fn named(bytes: &[u8]) -> Option<String> {
    let value: Value = serde_json::from_slice(bytes).ok()?;
    if value.get("schema")?.as_str()? != SCHEMA {
        return None;
    }
    value.get("sha256")?.as_str().map(str::to_owned)
}

#[cfg(test)]
mod tests;
