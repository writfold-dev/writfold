//! Small check summary retained by a crawl gate (`writfold-crawl-check/1`, #1620/#1621).
use serde::Deserialize;
use serde_json::json;

use crate::CodecError;
use crate::snapshot::report::{stop_of, verdict_of};

pub const CHECK_SCHEMA: &str = "writfold-crawl-check/1";

/// Compact verdict file written by `writfold kb snapshots check --out FILE`.
/// Always a few hundred bytes regardless of how many rows the report held.
#[tauten::persisted]
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CheckReport {
    schema: String,
    pub store: String,
    pub rev: String,
    pub report: String,
    pub report_sha256: String,
    pub owed_sha256: String,
    pub checked_at: String,
    pub handin: String,
    pub claimed: String,
    pub stop: String,
    pub owed: u64,
    pub answered: u64,
    pub left: u64,
    pub findings: u64,
    pub blocking: u64,
    pub withheld: u64,
    pub unsound: u64,
    pub gone: u64,
}

/// Counts carried into [`CheckReport`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CheckCounts {
    pub owed: u64,
    pub answered: u64,
    pub left: u64,
    pub findings: u64,
    pub blocking: u64,
    pub withheld: u64,
    pub unsound: u64,
    pub gone: u64,
}

/// Identification and verdict metadata carried into [`CheckReport::new`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CheckMeta {
    pub store: String,
    pub rev: String,
    pub report: String,
    pub report_sha256: String,
    pub owed_sha256: String,
    pub checked_at: String,
    pub handin: String,
    pub claimed: String,
    pub stop: String,
}

impl CheckReport {
    pub fn new(meta: CheckMeta, counts: CheckCounts) -> Self {
        Self {
            schema: CHECK_SCHEMA.to_owned(),
            store: meta.store,
            rev: meta.rev,
            report: meta.report,
            report_sha256: meta.report_sha256,
            owed_sha256: meta.owed_sha256,
            checked_at: meta.checked_at,
            handin: meta.handin,
            claimed: meta.claimed,
            stop: meta.stop,
            owed: counts.owed,
            answered: counts.answered,
            left: counts.left,
            findings: counts.findings,
            blocking: counts.blocking,
            withheld: counts.withheld,
            unsound: counts.unsound,
            gone: counts.gone,
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let value = json!({
            "schema": self.schema,
            "store": self.store,
            "rev": self.rev,
            "report": self.report,
            "report_sha256": self.report_sha256,
            "owed_sha256": self.owed_sha256,
            "checked_at": self.checked_at,
            "handin": self.handin,
            "claimed": self.claimed,
            "stop": self.stop,
            "owed": self.owed,
            "answered": self.answered,
            "left": self.left,
            "findings": self.findings,
            "blocking": self.blocking,
            "withheld": self.withheld,
            "unsound": self.unsound,
            "gone": self.gone,
        });
        let mut out = serde_json::to_vec_pretty(&value).unwrap_or_default();
        out.push(b'\n');
        out
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, CodecError> {
        let r: Self = serde_json::from_slice(bytes)
            .map_err(|e| CodecError::malformed(format!("check.json: {e}")))?;
        if r.schema != CHECK_SCHEMA {
            return Err(CodecError::malformed("check.json: another schema"));
        }
        if verdict_of(&r.handin).is_none() || verdict_of(&r.claimed).is_none() {
            return Err(CodecError::malformed("check.json: unknown verdict"));
        }
        if stop_of(&r.stop).is_none() {
            return Err(CodecError::malformed("check.json: unknown stop"));
        }
        Ok(r)
    }
}
