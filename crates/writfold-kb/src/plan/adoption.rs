//! Adoption files (#327, `docs/rfcs/2026-12-02-premise-pins.md`,
//! "Adoption: implementation amendment"): one file per adoption of one
//! premise of one done step, `runs/<run>/plan/adoptions/adopt-<step>@<record>.<n>.json`,
//! written create-new through the write protocol and never changed. The
//! name follows from the step, the record and the adoption's ordinal for
//! that premise, so a second adoption at the same ordinal is a write
//! conflict; the file ends with a digest over the rest (an edited one reads
//! invalid and is never in force). The directory is beside the plan's
//! events, not among them: the fold never reads an adoption, so no step's
//! state and no cursor moves.
//!
//! Reading, writing and naming are IO and tested here; which adoption is in
//! force and how a premise reads under it are
//! [`writfold_core::plan::adopt`].
use crate::gate::receipt::canonical;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;

pub const SCHEMA: &str = "writfold-plan-adoption/1";
/// The directory under a run's `plan/` that holds its adoptions.
pub const DIR: &str = "adoptions";

/// One adoption, as written and as read back.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Adoption {
    /// KB-relative path; empty until written or read.
    pub path: String,
    /// The step's path (`change#1/implement`).
    pub node: String,
    /// The premise's record ID.
    pub premise: String,
    /// Its ordinal among the adoptions of this premise of this step.
    pub ordinal: u64,
    /// The done event adopted for, and the SHA-256 of its bytes then.
    pub done: String,
    pub done_sha256: String,
    /// The revision in force before: the done event's, or the previous
    /// adoption's.
    pub from: String,
    /// The record's file and the revision adopted.
    pub to_path: String,
    pub to: String,
    pub reason: String,
    pub by: String,
    pub recorded: String,
}

/// A record ID as a file-name part: `/` as `~` and `:` as `+` (an ID
/// holds neither `~` nor `+`, so two IDs never share a name).
fn encode_record(id: &str) -> String {
    id.replace('/', "~").replace(':', "+")
}

/// The file name an adoption must have.
pub fn name(a: &Adoption) -> String {
    format!(
        "adopt-{}@{}.{}.json",
        super::event::encode(&a.node),
        encode_record(&a.premise),
        a.ordinal
    )
}

/// The directory of a run's adoptions, KB-relative.
pub fn dir(run_dir: &str) -> String {
    format!("{run_dir}/{}/{DIR}", super::event::DIR)
}

fn digest_of(value: &Value) -> String {
    format!(
        "sha256:{}",
        crate::index::hex(&Sha256::digest(canonical(value).as_bytes()))
    )
}

/// The file's bytes: two-space JSON ending in a line break, its digest last.
pub fn bytes(run: &str, a: &Adoption) -> Vec<u8> {
    let mut value = json!({
        "schema": SCHEMA, "run": run, "node": a.node, "premise": a.premise,
        "ordinal": a.ordinal,
        "done": {"path": a.done, "sha256": a.done_sha256},
        "from": a.from,
        "to": {"path": a.to_path, "blob": a.to},
        "reason": a.reason, "by": a.by, "recorded": a.recorded,
    });
    let digest = digest_of(&value);
    if let Value::Object(map) = &mut value {
        map.insert("digest".into(), Value::String(digest));
    }
    let mut out = serde_json::to_vec_pretty(&value).unwrap_or_default();
    out.push(b'\n');
    out
}

type Parsed<T> = std::result::Result<T, String>;

fn text(v: &Value, key: &str) -> Parsed<String> {
    (v.get(key).and_then(Value::as_str))
        .filter(|t| !t.is_empty() && !t.contains(['\n', '\r']))
        .map(str::to_owned)
        .ok_or_else(|| format!("{key} is missing or not a one-line string"))
}

/// Read one adoption of `run` filed as `file`, checking its schema, digest,
/// run and that its file name is the one its content implies.
pub fn parse(input: &str, run: &str, file: &str) -> Parsed<Adoption> {
    let mut value: Value = serde_json::from_str(input).map_err(|e| format!("not JSON ({e})"))?;
    let claimed = value.as_object_mut().and_then(|m| m.remove("digest"));
    if value.get("schema").and_then(Value::as_str) != Some(SCHEMA) {
        return Err(format!("schema is not {SCHEMA}"));
    }
    if claimed.as_ref().and_then(Value::as_str) != Some(digest_of(&value).as_str()) {
        return Err(
            "not written by writfold kb plan repin (its digest does not match its content)".into(),
        );
    }
    if text(&value, "run")? != run {
        return Err("its run does not match where it is filed".into());
    }
    let (done, to) = (&value["done"], &value["to"]);
    let a = Adoption {
        path: String::new(),
        node: text(&value, "node")?,
        premise: text(&value, "premise")?,
        ordinal: (value.get("ordinal").and_then(Value::as_u64))
            .filter(|n| *n > 0)
            .ok_or("ordinal is missing or not a positive count")?,
        done: text(done, "path")?,
        done_sha256: text(done, "sha256")?,
        from: text(&value, "from")?,
        to_path: text(to, "path")?,
        to: text(to, "blob")?,
        reason: text(&value, "reason")?,
        by: text(&value, "by")?,
        recorded: text(&value, "recorded")?,
    };
    if name(&a) != file {
        return Err(format!("its content names {}, not this file", name(&a)));
    }
    Ok(a)
}

/// The adoptions of the run filed under `run_dir`, oldest first (by
/// ordinal, then path), and the files that do not read: (path, why).
pub fn read(root: &Path, run_dir: &str, run: &str) -> (Vec<Adoption>, Vec<(String, String)>) {
    let rel = dir(run_dir);
    let mut names: Vec<String> = std::fs::read_dir(root.join(&rel))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".json") && !n.starts_with('.'))
        .collect();
    names.sort();
    let (mut good, mut bad) = (Vec::new(), Vec::new());
    for n in names {
        let path = format!("{rel}/{n}");
        let parsed = std::fs::read_to_string(root.join(&path))
            .map_err(|e| format!("cannot be read ({e})"))
            .and_then(|t| parse(&t, run, &n));
        match parsed {
            Ok(a) => good.push(Adoption { path, ..a }),
            Err(why) => bad.push((path, why)),
        }
    }
    good.sort_by(|a, b| (a.ordinal, &a.path).cmp(&(b.ordinal, &b.path)));
    (good, bad)
}

/// The ordinal the next adoption of `premise` on `node` takes: one more
/// than the greatest written.
pub fn next_ordinal(adoptions: &[Adoption], node: &str, premise: &str) -> u64 {
    (adoptions.iter())
        .filter(|a| a.node == node && a.premise == premise)
        .map(|a| a.ordinal)
        .max()
        .unwrap_or(0)
        + 1
}

#[cfg(test)]
mod tests {
    use super::{Adoption, bytes, name, parse};

    fn one() -> Adoption {
        Adoption {
            path: String::new(),
            node: "retire#1/retire".into(),
            premise: "team/HBR-7".into(),
            ordinal: 2,
            done: "runs/r/plan/done-retire.1~retire.json".into(),
            done_sha256: "sha256:aa".into(),
            from: "3f2a".into(),
            to_path: "tickets/hbr-7.md".into(),
            to: "77d0".into(),
            reason: "the edit keeps the decision".into(),
            by: "owner".into(),
            recorded: "2026-12-03T00:00:00Z".into(),
        }
    }

    #[test]
    fn an_adoption_round_trips_and_an_edit_reads_invalid() -> Result<(), String> {
        let a = one();
        assert_eq!(name(&a), "adopt-retire.1~retire@team~HBR-7.2.json");
        let text = String::from_utf8(bytes("r", &a)).map_err(|e| e.to_string())?;
        assert_eq!(parse(&text, "r", &name(&a))?, a);
        assert!(parse(&text, "other", &name(&a)).is_err());
        assert!(parse(&text, "r", "adopt-retire.1~retire@team~HBR-7.3.json").is_err());
        let edited = text.replace("keeps", "kept");
        assert!(parse(&edited, "r", &name(&a)).is_err());
        Ok(())
    }
}
