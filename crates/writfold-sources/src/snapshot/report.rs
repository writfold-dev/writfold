//! Crawl report (`writfold-crawl-report/2`) and report filename codec (#1620).
use serde::Deserialize;
use serde_json::{Map, Value, json};
use writfold_core::crawl::{Outcome, Stop, Verdict};

use crate::CodecError;
use crate::instant;
use crate::snapshot::is_bare_name;

/// The schema of a crawl run's report (`writfold-crawl-report/2`).
pub const REPORT_SCHEMA: &str = "writfold-crawl-report/2";

/// Build the report filename `<started>-<8 hex>.json` for `writfold-crawl`.
pub fn report_name(started: &str, config_digest: &str) -> Option<String> {
    let compact = instant::compact_of(started)?;
    let hex = config_digest
        .strip_prefix("sha256:")
        .unwrap_or(config_digest);
    let short = hex.get(..8)?;
    if !short.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(format!("{compact}-{}.json", short.to_ascii_lowercase()))
}

/// Parse a report filename: `<YYYYMMDDTHHMMSSZ>.json` or
/// `<YYYYMMDDTHHMMSSZ>-<suffix>.json`. Returns its `started` instant.
pub fn parse_report_name(name: &str) -> Option<i64> {
    if !is_bare_name(name) {
        return None;
    }
    let stem = name.strip_suffix(".json")?;
    let prefix = stem.get(..16)?;
    let started = instant::parse_compact(prefix)?;
    let rest = stem.get(16..)?;
    if rest.is_empty() || (rest.starts_with('-') && rest.len() > 1) {
        Some(started)
    } else {
        None
    }
}

pub fn outcome_word(o: Outcome) -> &'static str {
    match o {
        Outcome::Kept => "kept",
        Outcome::Reused => "reused",
        Outcome::Confirmed => "confirmed",
        Outcome::Withheld => "withheld",
        Outcome::Unavailable => "unavailable",
        Outcome::Denied => "denied",
        Outcome::Gone => "gone",
        Outcome::NotExamined => "not_examined",
        Outcome::Error => "error",
    }
}

pub fn outcome_of(word: &str) -> Option<Outcome> {
    Some(match word {
        "kept" => Outcome::Kept,
        "reused" => Outcome::Reused,
        "confirmed" => Outcome::Confirmed,
        "withheld" => Outcome::Withheld,
        "unavailable" => Outcome::Unavailable,
        "denied" => Outcome::Denied,
        "gone" => Outcome::Gone,
        "not_examined" => Outcome::NotExamined,
        "error" => Outcome::Error,
        _ => return None,
    })
}

pub fn stop_word(stop: Stop) -> &'static str {
    match stop {
        Stop::Done => "done",
        Stop::Budget => "budget",
        Stop::Cut => "cut",
    }
}

pub fn stop_of(word: &str) -> Option<Stop> {
    Some(match word {
        "done" => Stop::Done,
        "budget" => Stop::Budget,
        "cut" => Stop::Cut,
        _ => return None,
    })
}

pub fn verdict_word(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Whole => "whole",
        Verdict::Incomplete => "incomplete",
        Verdict::Gone => "gone",
        Verdict::Violated => "violated",
        Verdict::Error => "error",
    }
}

pub fn verdict_of(word: &str) -> Option<Verdict> {
    Some(match word {
        "whole" => Verdict::Whole,
        "incomplete" => Verdict::Incomplete,
        "gone" => Verdict::Gone,
        "violated" => Verdict::Violated,
        "error" => Verdict::Error,
        _ => return None,
    })
}

/// One row of `outcomes` in `writfold-crawl-report/2`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct OutcomeRow {
    pub source: String,
    pub locator: String,
    pub outcome: String,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub seen: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

impl OutcomeRow {
    pub fn outcome_kind(&self) -> Option<Outcome> {
        outcome_of(&self.outcome)
    }

    fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("source".into(), json!(self.source));
        map.insert("locator".into(), json!(self.locator));
        map.insert("outcome".into(), json!(self.outcome));
        if let Some(v) = &self.file {
            map.insert("file".into(), json!(v));
        }
        if let Some(v) = &self.sha256 {
            map.insert("sha256".into(), json!(v));
        }
        if let Some(v) = &self.seen {
            map.insert("seen".into(), json!(v));
        }
        if let Some(v) = &self.reason {
            map.insert("reason".into(), json!(v));
        }
        Value::Object(map)
    }
}

/// One row of `left`: a key the run knew of and did not take up.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct LeftRow {
    pub source: String,
    pub locator: String,
    #[serde(default)]
    pub reason: Option<String>,
}

impl LeftRow {
    fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("source".into(), json!(self.source));
        map.insert("locator".into(), json!(self.locator));
        if let Some(v) = &self.reason {
            map.insert("reason".into(), json!(v));
        }
        Value::Object(map)
    }
}

/// One row of `findings`: what the tool's own checks found.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FindingRow {
    pub check: String,
    pub source: String,
    pub locator: String,
    pub blocking: bool,
    pub text: String,
}

impl FindingRow {
    fn to_value(&self) -> Value {
        json!({
            "check": self.check,
            "source": self.source,
            "locator": self.locator,
            "blocking": self.blocking,
            "text": self.text,
        })
    }
}

/// A crawl run report (`writfold-crawl-report/2`).
#[tauten::persisted]
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Report {
    schema: String,
    pub by: String,
    #[serde(default)]
    pub config: Option<String>,
    pub started: String,
    pub ended: String,
    pub stop: String,
    pub claimed: String,
    pub outcomes: Vec<OutcomeRow>,
    #[serde(default)]
    pub left: Vec<LeftRow>,
    #[serde(default)]
    pub findings: Vec<FindingRow>,
    #[serde(default)]
    pub tool: Option<Value>,
}

/// Run metadata carried into [`Report::new`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReportMeta {
    pub by: String,
    pub config: Option<String>,
    pub started: String,
    pub ended: String,
    pub stop: Stop,
    pub claimed: Verdict,
}

impl Report {
    pub fn new(
        meta: ReportMeta,
        outcomes: Vec<OutcomeRow>,
        left: Vec<LeftRow>,
        findings: Vec<FindingRow>,
    ) -> Self {
        Self {
            schema: REPORT_SCHEMA.to_owned(),
            by: meta.by,
            config: meta.config,
            started: meta.started,
            ended: meta.ended,
            stop: stop_word(meta.stop).to_owned(),
            claimed: verdict_word(meta.claimed).to_owned(),
            outcomes,
            left,
            findings,
            tool: None,
        }
    }

    pub fn stop_kind(&self) -> Option<Stop> {
        stop_of(&self.stop)
    }

    pub fn claimed_kind(&self) -> Option<Verdict> {
        verdict_of(&self.claimed)
    }

    /// Two-space pretty JSON ending in a line break.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut map = Map::new();
        map.insert("schema".into(), json!(self.schema));
        map.insert("by".into(), json!(self.by));
        if let Some(config) = &self.config {
            map.insert("config".into(), json!(config));
        }
        map.insert("started".into(), json!(self.started));
        map.insert("ended".into(), json!(self.ended));
        map.insert("stop".into(), json!(self.stop));
        map.insert("claimed".into(), json!(self.claimed));
        map.insert(
            "outcomes".into(),
            Value::Array(self.outcomes.iter().map(OutcomeRow::to_value).collect()),
        );
        map.insert(
            "left".into(),
            Value::Array(self.left.iter().map(LeftRow::to_value).collect()),
        );
        map.insert(
            "findings".into(),
            Value::Array(self.findings.iter().map(FindingRow::to_value).collect()),
        );
        if let Some(tool) = &self.tool {
            map.insert("tool".into(), tool.clone());
        }
        let mut out = serde_json::to_vec_pretty(&Value::Object(map)).unwrap_or_default();
        out.push(b'\n');
        out
    }

    /// Strict parse of `writfold-crawl-report/2`.
    pub fn parse(bytes: &[u8]) -> Result<Self, CodecError> {
        let raw: Value = serde_json::from_slice(bytes)
            .map_err(|e| CodecError::malformed(format!("crawl report: {e}")))?;
        if let Some(tool) = raw.get("tool")
            && !tool.is_object()
        {
            return Err(CodecError::malformed(
                "crawl report: `tool` must be a JSON object",
            ));
        }
        let r: Self = serde_json::from_value(raw)
            .map_err(|e| CodecError::malformed(format!("crawl report: {e}")))?;
        if r.schema != REPORT_SCHEMA {
            return Err(CodecError::malformed("crawl report: another schema"));
        }
        if stop_of(&r.stop).is_none() {
            return Err(CodecError::malformed(format!(
                "crawl report: unknown stop `{}`",
                r.stop
            )));
        }
        if verdict_of(&r.claimed).is_none() {
            return Err(CodecError::malformed(format!(
                "crawl report: unknown claimed verdict `{}`",
                r.claimed
            )));
        }
        let started = instant::parse(&r.started)
            .ok_or_else(|| CodecError::malformed("crawl report: invalid `started` timestamp"))?;
        let ended = instant::parse(&r.ended)
            .ok_or_else(|| CodecError::malformed("crawl report: invalid `ended` timestamp"))?;
        if ended < started {
            return Err(CodecError::malformed(
                "crawl report: `ended` is before `started`",
            ));
        }
        for o in &r.outcomes {
            if outcome_of(&o.outcome).is_none() {
                return Err(CodecError::malformed(format!(
                    "crawl report: unknown outcome `{}`",
                    o.outcome
                )));
            }
        }
        Ok(r)
    }
}
