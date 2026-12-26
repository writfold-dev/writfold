//! Gate receipts: one JSON file per evaluation,
//! `runs/<run>/gates/<gate>-<UTC compact time>-<6 hex>.json`, written
//! create-new through the write protocol by `gate run` and by nothing else.
//! A receipt binds the gate and its definition digest, the subject (repo,
//! commit, scope digest, dirty paths in scope), the command, how it ended,
//! digests of the retained output tails, the evaluator and the time, and
//! ends with `digest`, the SHA-256 of all of that in canonical form.
//!
//! The digest makes a hand-edited or hand-written receipt read as invalid
//! unless its author recomputes it: it resists mistakes, not adversaries.
//! What resists tampering is Git history (a receipt is a tracked file) and
//! `gate verify`, which re-runs the command at the recorded commit.
use super::def::Definition;
use super::exec::Evaluation;
use super::retain::{self, Gathered, Retained};
use super::subject::Scoped;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use writfold_core::gate::{Ending, Kept, Outcome, answered, outcome_kept};

pub const SCHEMA: &str = "writfold-gate-receipt/1";
/// The directory of a run that holds its gate receipts.
pub const DIR: &str = "gates";

/// The evaluator every receipt names: this program.
pub fn evaluator() -> String {
    format!("writfold {}", env!("CARGO_PKG_VERSION"))
}

pub(crate) fn sha(bytes: &[u8]) -> String {
    format!("sha256:{}", crate::index::hex(&Sha256::digest(bytes)))
}

/// Objects with sorted keys, no spaces: the form the digest is taken over.
pub fn canonical(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let parts: Vec<String> = keys
                .into_iter()
                .map(|k| format!("{}:{}", Value::String(k.clone()), canonical(&map[k])))
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(canonical).collect();
            format!("[{}]", parts.join(","))
        }
        other => other.to_string(),
    }
}

/// Everything a receipt records, before its digest.
pub struct Facts<'a> {
    pub definition: &'a Definition,
    pub run: &'a str,
    pub repo: &'a str,
    pub repository_key: Option<&'a str>,
    pub commit: &'a str,
    pub scoped: &'a Scoped,
    pub evaluation: &'a Evaluation,
    pub subject_moved: bool,
    pub recorded: &'a str,
    /// One more than the highest `seq` among the run's receipts of this
    /// gate on this subject: the order receipts are judged in ([`order`]).
    pub seq: u64,
    /// What was kept of the files the gate declares in `retain`; `None`
    /// when it declares none, so its receipt has the bytes it always had.
    pub kept: Option<&'a Gathered>,
    /// The KB record the run is about (`gate run --record ID`, #295);
    /// `None` for a repository subject, whose receipt keeps its bytes.
    pub record: Option<&'a super::record::About>,
    /// The declared premises' revisions read before the command (#326);
    /// empty when none are declared, so the receipt keeps its bytes.
    pub premises: &'a [crate::plan::premise::Recorded],
    /// The change base handed to the command and recorded (#507); `None`
    /// when the gate declares none, so the receipt keeps its bytes.
    pub base: Option<&'a super::base::Pinned>,
}

/// The argv a receipt records: the definition's, or for a run-record gate
/// (which runs no command) `run-record` and its requirements.
pub fn command(d: &Definition) -> Vec<String> {
    match d.run_record() {
        true => std::iter::once("run-record".to_owned())
            .chain(d.require.iter().cloned())
            .collect(),
        false => d.argv.clone(),
    }
}

/// The order receipts are judged in, oldest first: by `seq`, then by file
/// name. No clock enters: `recorded` is shown, never compared. Two clones
/// that each wrote the same `seq` are ordered by name. A receipt without a
/// `seq` is not a receipt (pre-alpha: no reader for older formats).
pub fn order(a: (&str, &Receipt), b: (&str, &Receipt)) -> std::cmp::Ordering {
    writfold_core::order::cmp((a.1.seq, a.0), (b.1.seq, b.0))
}

/// The receipt's bytes: two-space JSON ending in a line break.
pub fn bytes(f: &Facts<'_>) -> Vec<u8> {
    let d = f.definition;
    let e = f.evaluation;
    let stream = |tail: &writfold_runtime::process::Tail| json!({"bytes": tail.total, "tail_bytes": tail.bytes.len(), "tail": sha(&tail.bytes)});
    let mut value = json!({
        "schema": SCHEMA,
        "gate": d.id,
        "version": d.version,
        "class": d.class,
        "definition": {
            "digest": d.digest,
            "origin": d.origin.name(),
            "path": d.path,
            "scope": d.scope,
        },
        "run": f.run,
        "subject": {
            "repo": f.repo,
            "commit": f.commit,
            "scope": f.scoped.digest,
            "form": super::subject::FORM,
            "paths": f.scoped.paths,
            "dirty": f.scoped.dirty,
            "dirty_digest": f.scoped.dirty_digest,
        },
        "command": {"argv": command(d), "workdir": d.workdir, "timeout_seconds": d.timeout_seconds},
        "result": {
            "outcome": outcome_kept(e.ending, f.subject_moved, answered(e.ending, &d.unknown_exit), f.kept.map_or(Kept::Nothing, Gathered::kept)).name(),
            "exit_code": e.exit_code,
            "signal": e.signal,
            "timed_out": e.timed_out,
            "error": e.error,
            "subject_moved": f.subject_moved,
            "duration_ms": e.duration_ms,
        },
        "output": {"stdout": stream(&e.stdout), "stderr": stream(&e.stderr)},
        "evaluator": evaluator(),
        "recorded": f.recorded,
        "seq": f.seq,
    });
    if let Some(kept) = f.kept {
        kept.record(&mut value);
    }
    if let (Some(key), Some(subject)) = (f.repository_key, value.get_mut("subject")) {
        subject["repository_key"] = json!(key);
    }
    if let (Some(about), Some(subject)) = (f.record, value.get_mut("subject")) {
        subject["record"] = json!({"id": about.id, "digest": about.digest});
    }
    // Only when listed, so a receipt without it keeps its bytes (#238).
    if let (false, Some(command)) = (d.unknown_exit.is_empty(), value.get_mut("command")) {
        command["unknown_exit"] = json!(d.unknown_exit);
    }
    if let (Some(contained), Some(command)) = (e.contained, value.get_mut("command")) {
        command["contained"] = json!(contained);
        if let Some(cover) = &d.contain {
            command["outputs"] = json!(cover.outputs);
            command["network"] = json!(cover.network);
        }
    }
    if let Some(base) = f.base {
        value["base"] = json!({"given": base.given, "commit": base.commit});
    }
    let mut value = crate::plan::premise::with(value, f.premises);
    let digest = sha(canonical(&value).as_bytes());
    if let Value::Object(map) = &mut value {
        map.insert("digest".into(), Value::String(digest));
    }
    let mut out = serde_json::to_vec_pretty(&value).unwrap_or_default();
    out.push(b'\n');
    out
}

/// A valid receipt, as read back.
#[derive(Clone, Debug)]
pub struct Receipt {
    /// Verified over the full object, including unknown fields.
    pub digest: String,
    /// Optional capture metadata. A duplicate key anywhere disqualifies the
    /// filing for capture, without changing the ordinary /1 judgment.
    pub(crate) repository_key: Option<String>,
    pub gate: String,
    pub class: String,
    pub definition: String,
    /// `kb` or `repo`: where the definition was read from.
    pub origin: String,
    /// The definition's scope patterns when the receipt was written.
    pub patterns: Vec<String>,
    pub run: String,
    pub repo: String,
    pub commit: String,
    pub scope: String,
    /// The form of that digest ([`super::subject::FORM`]).
    pub form: u64,
    pub paths: u64,
    pub dirty: u64,
    pub argv: Vec<String>,
    pub workdir: String,
    pub timeout_seconds: u64,
    /// The definition's `unknown_exit` when it ran (#238); empty when not
    /// recorded.
    pub unknown_exit: Vec<i32>,
    pub outcome: Outcome,
    pub exit_code: Option<i64>,
    pub ending: Ending,
    pub duration_ms: u64,
    pub recorded: String,
    /// The judging order ([`order`]).
    pub seq: u64,
    /// Files kept with the receipt ([`super::retain`]); checked against
    /// the KB on every read ([`filed`]).
    pub retained: Vec<Retained>,
    /// Missing names from the same verified object. `None` for an inconsistent
    /// field pair, `Some([])` when nothing is declared or all files were kept.
    evidence_missing: Option<Vec<String>>,
    /// The KB record this receipt is about, as its id and the digest of
    /// its bytes then (#295); `None` for a repository subject.
    pub record: Option<super::record::About>,
    /// The premise revisions it recorded (#326), in declared order.
    pub premises: Vec<crate::plan::premise::Recorded>,
    /// The change base it recorded (#507); `None` when it recorded none.
    pub base: Option<super::base::Pinned>,
    /// Whether its command ran in the sandbox (#456); `None` when the
    /// receipt does not say.
    pub contained: Option<bool>,
    /// The outputs and network its definition declared, as recorded.
    pub cover: Option<super::contain::Cover>,
}

impl Receipt {
    /// The exact inventory for an exit witness or replay. The ordinary reader
    /// already checked retained file names, but not missing names or uniqueness.
    pub(crate) fn retention_names(&self) -> Option<BTreeSet<&str>> {
        let missing = self.evidence_missing.as_ref()?;
        if self.retained.len().checked_add(missing.len())? > retain::MAX_FILES {
            return None;
        }
        let mut names = BTreeSet::new();
        let mut remaining = retain::MAX_TOTAL;
        for file in &self.retained {
            if file.bytes > retain::MAX_FILE || !names.insert(file.name.as_str()) {
                return None;
            }
            remaining = remaining.checked_sub(file.bytes)?;
        }
        for name in missing {
            if !retain::well_named(name) || !names.insert(name.as_str()) {
                return None;
            }
        }
        Some(names)
    }
}

fn at<'a>(value: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter().try_fold(value, |v, key| v.get(key))
}

fn s(value: &Value, path: &[&str]) -> Result<String, String> {
    at(value, path)
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty() && !t.contains(['\n', '\r']))
        .map(str::to_owned)
        .ok_or_else(|| format!("{} is missing or not a one-line string", path.join(".")))
}

fn n(value: &Value, path: &[&str]) -> Result<u64, String> {
    at(value, path)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("{} is missing or not a count", path.join(".")))
}

fn maybe_i(value: &Value, path: &[&str]) -> Result<Option<i64>, String> {
    match at(value, path) {
        Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_i64()
            .map(Some)
            .ok_or_else(|| format!("{} is not an integer", path.join("."))),
        None => Err(format!("{} is missing", path.join("."))),
    }
}

fn flag(value: &Value, path: &[&str]) -> Result<bool, String> {
    at(value, path)
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("{} is missing or not true/false", path.join(".")))
}

/// `command.unknown_exit`: absent is none listed.
fn exit_list(value: &Value) -> Result<Vec<i32>, String> {
    match at(value, &["command", "unknown_exit"]) {
        None => Ok(Vec::new()),
        Some(Value::Array(items)) if !items.is_empty() => items
            .iter()
            .map(|i| i.as_i64().and_then(|n| i32::try_from(n).ok()))
            .collect::<Option<Vec<i32>>>()
            .ok_or_else(|| "command.unknown_exit is not a list of exit statuses".into()),
        Some(_) => Err("command.unknown_exit is not a list of exit statuses".into()),
    }
}

fn strings(value: &Value, path: &[&str]) -> Result<Vec<String>, String> {
    let wrong = || format!("{} is not a non-empty list of strings", path.join("."));
    match at(value, path) {
        Some(Value::Array(items)) if !items.is_empty() => items
            .iter()
            .map(|i| i.as_str().map(str::to_owned).ok_or_else(wrong))
            .collect(),
        _ => Err(wrong()),
    }
}

/// How the receipt says the command ended, if its fields agree.
#[expect(
    clippy::map_err_ignore,
    reason = "TryFromIntError carries no data; the refusal names the quantity that was out of range"
)]
fn ending(value: &Value) -> Result<Ending, String> {
    let error = !matches!(at(value, &["result", "error"]), Some(Value::Null) | None);
    let timed_out = flag(value, &["result", "timed_out"])?;
    let signal = maybe_i(value, &["result", "signal"])?;
    let code = maybe_i(value, &["result", "exit_code"])?;
    match (error, timed_out, signal, code) {
        (true, false, None, None) => Ok(Ending::Error),
        (false, true, None, None) => Ok(Ending::TimedOut),
        (false, false, Some(_), None) => Ok(Ending::Signaled),
        (false, false, None, Some(code)) => i32::try_from(code)
            .map(Ending::Exited)
            .map_err(|_| "exit_code is out of range".into()),
        _ => Err("result fields disagree about how the command ended".into()),
    }
}

/// Read one receipt of `run`, named `name` (`<gate>-….json`), checking its
/// schema, evaluator, fields, the agreement of its outcome with how the
/// command ended, and its digest. The error says why it is invalid.
pub fn parse(text: &str, run: &str, name: &str) -> Result<Receipt, String> {
    let mut value: Value = serde_json::from_str(text).map_err(|e| format!("not JSON ({e})"))?;
    let Some(map) = value.as_object_mut() else {
        return Err("not a JSON object".into());
    };
    let claimed = map.remove("digest");
    if s(&Value::Object(map.clone()), &["schema"])? != SCHEMA {
        return Err(format!("schema is not {SCHEMA}"));
    }
    let digest = sha(canonical(&value).as_bytes());
    if claimed.as_ref().and_then(Value::as_str) != Some(digest.as_str()) {
        return Err(
            "not written by writfold gate run (its digest does not match its content)".into(),
        );
    }
    let evaluator = s(&value, &["evaluator"])?;
    if !evaluator.starts_with("writfold ") {
        return Err(format!("evaluator {evaluator} is not writfold"));
    }
    let gate = s(&value, &["gate"])?;
    let receipt_run = s(&value, &["run"])?;
    if receipt_run != run || !name.starts_with(&format!("{gate}-")) {
        return Err("its run or gate does not match where it is filed".into());
    }
    let ending = ending(&value)?;
    let moved = flag(&value, &["result", "subject_moved"])?;
    let stated = Outcome::parse(&s(&value, &["result", "outcome"])?)
        .ok_or("result.outcome is not pass, fail or unknown")?;
    let inventory = retain::inventory(&value)?;
    let unknown_exit = exit_list(&value)?;
    let answered = answered(ending, &unknown_exit);
    if stated != outcome_kept(ending, moved, answered, inventory.kept) {
        return Err("its outcome disagrees with how the command ended".into());
    }
    let argv = strings(&value, &["command", "argv"])?;
    let class = s(&value, &["class"])?;
    // A run-record gate has no scope: its subject is the run's records.
    let patterns = match (class.as_str(), at(&value, &["definition", "scope"])) {
        (super::def::RUN_RECORD, Some(Value::Array(items))) if items.is_empty() => Vec::new(),
        _ => strings(&value, &["definition", "scope"])?,
    };
    Ok(Receipt {
        digest,
        repository_key: at(&value, &["subject", "repository_key"])
            .and_then(Value::as_str)
            .filter(|_| crate::catalog::source::duplicate_key(text).is_none())
            .map(str::to_owned),
        gate,
        class,
        definition: s(&value, &["definition", "digest"])?,
        origin: s(&value, &["definition", "origin"])?,
        patterns,
        run: receipt_run,
        repo: s(&value, &["subject", "repo"])?,
        commit: s(&value, &["subject", "commit"])?,
        scope: s(&value, &["subject", "scope"])?,
        form: super::subject::form_of(&value),
        paths: n(&value, &["subject", "paths"])?,
        dirty: n(&value, &["subject", "dirty"])?,
        argv,
        workdir: s(&value, &["command", "workdir"])?,
        timeout_seconds: n(&value, &["command", "timeout_seconds"])?,
        unknown_exit,
        outcome: stated,
        exit_code: maybe_i(&value, &["result", "exit_code"])?,
        ending,
        duration_ms: n(&value, &["result", "duration_ms"])?,
        recorded: s(&value, &["recorded"])?,
        seq: at(&value, &["seq"])
            .and_then(serde_json::Value::as_u64)
            .filter(|n| *n > 0)
            .ok_or("seq is missing or not a count")?,
        retained: inventory.retained,
        evidence_missing: inventory.missing,
        record: record_of(&value)?,
        premises: crate::plan::premise::parse(&value)?,
        base: base_of(&value)?,
        contained: at(&value, &["command", "contained"]).and_then(Value::as_bool),
        cover: super::contain::cover_of(&value)?,
    })
}

/// `base`: absent for a gate that declares none, else the name given and
/// the commit it resolved to, both one-line strings.
fn base_of(value: &Value) -> Result<Option<super::base::Pinned>, String> {
    match at(value, &["base"]) {
        None => Ok(None),
        Some(_) => {
            let given = s(value, &["base", "given"])?;
            let commit = s(value, &["base", "commit"])?;
            if !super::base::is_revision(&given) || commit.is_empty() {
                return Err("base names no revision or no commit".into());
            }
            Ok(Some(super::base::Pinned { given, commit }))
        }
    }
}

/// `subject.record`: absent for a repository subject, else its id and
/// digest, both one-line strings.
fn record_of(value: &Value) -> Result<Option<super::record::About>, String> {
    match at(value, &["subject", "record"]) {
        None => Ok(None),
        Some(_) => Ok(Some(super::record::About {
            id: s(value, &["subject", "record", "id"])?,
            digest: s(value, &["subject", "record", "digest"])?,
        })),
    }
}

/// A short form of how it ended: `exit=N`, `signal=N`, `timeout` or
/// `error`; an exit status the definition listed says so (#238).
pub fn ended(r: &Receipt) -> String {
    match r.ending {
        Ending::Exited(code) if r.unknown_exit.contains(&code) => {
            format!("exit={code} (listed in unknown_exit: the check did not run)")
        }
        Ending::Exited(code) => format!("exit={code}"),
        Ending::Signaled => "signal".into(),
        Ending::TimedOut => "timeout".into(),
        Ending::Error => "error".into(),
    }
}

/// One receipt file of a run.
pub struct Filed {
    /// KB-relative path.
    pub path: String,
    pub name: String,
    pub parsed: Result<Receipt, String>,
}

/// Every receipt file of the run whose directory is `run_dir`, by name.
pub fn filed(root: &std::path::Path, run_dir: &str, run: &str) -> Vec<Filed> {
    let dir = root.join(run_dir).join(DIR);
    let (names, fault) = crate::gate::discover::evidence(&dir, crate::gate::discover::list);
    let mut filed: Vec<Filed> = names
        .into_iter()
        .map(|name| {
            let path = format!("{run_dir}/{DIR}/{name}");
            let parsed = std::fs::read_to_string(root.join(&path))
                .map_err(|e| format!("unreadable ({e})"))
                .and_then(|text| parse(&text, run, &name))
                .and_then(|r| {
                    let stem = name.strip_suffix(".json").unwrap_or(&name);
                    retain::intact(&root.join(run_dir), stem, &r.retained).map(|()| r)
                });
            Filed { path, name, parsed }
        })
        .collect();
    filed.extend(fault.map(|why| Filed {
        path: format!("{run_dir}/{DIR}"),
        name: String::new(),
        parsed: Err(crate::gate::discover::unlisted_evidence(&why)),
    }));
    filed
}
