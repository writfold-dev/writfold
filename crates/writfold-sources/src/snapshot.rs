//! The snapshot record (`writfold-snapshot/1`) and its layout in a store:
//! fetched or handed-over bytes with a provenance file beside them. The KB
//! writes it for bytes a person handed over (`observe --snapshot`); the
//! crawler writes it for bytes it fetched. One type, two writers. Tested,
//! not proved.
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

use crate::CodecError;

pub const SCHEMA: &str = "writfold-snapshot/1";
/// The provenance file of `<file>` is `<file>.snapshot.json`.
pub const SUFFIX: &str = ".snapshot.json";
/// The schema of a crawl run's `report.json`.
pub const REPORT_SCHEMA: &str = "writfold-crawl-report/1";

/// SHA-256 of `bytes`, lower-case hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(64);
    for b in Sha256::digest(bytes) {
        // Two hex digits per byte: the high nibble, then the low one.
        out.extend(char::from_digit(u32::from(b >> 4), 16));
        out.extend(char::from_digit(u32::from(b & 15), 16));
    }
    out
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

/// How the bytes were obtained, when a tool fetched them.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq)]
pub struct Fetch {
    #[serde(default)]
    pub media_type: Option<String>,
    #[serde(default)]
    pub etag: Option<String>,
    #[serde(default)]
    pub last_modified: Option<String>,
}

/// A provenance record. `by` and `fetch` are absent when a person handed
/// the bytes over.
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
        }
    }

    /// The provenance file's bytes: two-space JSON with sorted keys ending
    /// in a line break. Absent optional keys `revision`, `run`, `for` and
    /// `note` read `null`; `by` and `fetch` are left out when absent.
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
                    ("media_type", &fetch.media_type),
                    ("etag", &fetch.etag),
                    ("last_modified", &fetch.last_modified),
                ] {
                    if let Some(v) = v {
                        f.insert(k.into(), json!(v));
                    }
                }
                map.insert("fetch".into(), Value::Object(f));
            }
        }
        let mut out = serde_json::to_vec_pretty(&value).unwrap_or_default();
        out.push(b'\n');
        out
    }

    /// A record from its file's bytes; `None` unless it is a complete
    /// `writfold-snapshot/1`.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let s: Self = serde_json::from_slice(bytes).ok()?;
        (s.schema == SCHEMA).then_some(s)
    }
}

/// How far past a reader's clock a record's `taken` may be, in seconds:
/// the difference allowed between the writer's clock and the reader's.
pub const SKEW_SECONDS: i64 = 300;

/// Why a reader does not take a record.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NotTaken {
    /// Its `file` is not the name of the file it stands beside.
    OtherFile,
    /// A symbolic link is on the way to it or to its file.
    Linked,
    /// Its `taken` is more than [`SKEW_SECONDS`] after the reader's clock,
    /// so its age would never pass a lifetime.
    Ahead,
}

impl NotTaken {
    /// The reason, as an answer says it.
    pub fn why(self) -> &'static str {
        match self {
            NotTaken::OtherFile => "its `file` is not the name of the file it stands beside",
            NotTaken::Linked => "a symbolic link is on the way to it",
            NotTaken::Ahead => "it is dated more than 5 minutes after the clock",
        }
    }
}

impl Snapshot {
    /// Whether a reader at `now` takes this record, found beside the file
    /// named `beside`. `file` must be that bare name: it is joined to the
    /// record's folder, so it names nothing else.
    pub fn taken_beside(&self, beside: &str, now: i64) -> Result<(), NotTaken> {
        let bare = !matches!(beside, "" | "." | "..") && !beside.contains(['/', '\\']);
        if !bare || self.file != beside {
            return Err(NotTaken::OtherFile);
        }
        match crate::instant::parse(&self.taken) {
            Some(taken) if taken.saturating_sub(now) > SKEW_SECONDS => Err(NotTaken::Ahead),
            _ => Ok(()),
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

/// One seed's outcome in a crawl report.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct SeedReport {
    pub locator: String,
    /// `kept`, `reused`, `unavailable`, `denied`, `gone`, `not_examined` or `error`.
    pub outcome: String,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub seen: Option<String>,
    /// The source citation of the page, at the time it was fetched.
    #[serde(default)]
    pub cite: Option<String>,
    /// Why the seed did not end kept or reused, in a few words; for one
    /// that did, what was left out of the store's records.
    #[serde(default)]
    pub reason: Option<String>,
}

/// `report.json` (`writfold-crawl-report/1`): one outcome per seed, the
/// seeds not examined, and the counts.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct Report {
    schema: String,
    pub outcomes: Vec<SeedReport>,
    #[serde(default)]
    pub not_examined: Vec<String>,
    #[serde(default)]
    pub counts: BTreeMap<String, u64>,
}

impl Report {
    /// A report whose counts are tallied from its outcomes.
    pub fn new(outcomes: Vec<SeedReport>, not_examined: Vec<String>) -> Self {
        let mut counts = BTreeMap::new();
        for o in &outcomes {
            let n = counts.entry(o.outcome.clone()).or_insert(0u64);
            *n = n.saturating_add(1);
        }
        Self {
            schema: REPORT_SCHEMA.to_owned(),
            outcomes,
            not_examined,
            counts,
        }
    }

    /// Two-space JSON ending in a line break.
    pub fn to_bytes(&self) -> Vec<u8> {
        let outcomes: Vec<Value> = self
            .outcomes
            .iter()
            .map(|o| {
                json!({
                    "locator": o.locator, "outcome": o.outcome, "file": o.file,
                    "sha256": o.sha256, "seen": o.seen, "cite": o.cite, "reason": o.reason,
                })
            })
            .collect();
        let value = json!({
            "schema": self.schema, "outcomes": outcomes,
            "not_examined": self.not_examined, "counts": self.counts,
        });
        let mut out = serde_json::to_vec_pretty(&value).unwrap_or_default();
        out.push(b'\n');
        out
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, CodecError> {
        let r: Self = serde_json::from_slice(bytes)
            .map_err(|e| CodecError::malformed(format!("report.json: {e}")))?;
        if r.schema != REPORT_SCHEMA {
            return Err(CodecError::malformed("report.json: another schema"));
        }
        Ok(r)
    }
}

#[cfg(test)]
mod tests;
