//! Delivery candidates: `runs/<run>/deliveries/<time>-<hex>/` holding
//! `candidate.md`, the exact payload that would be sent, and
//! `delivery.json`, its manifest (mode, audience, destination, and the
//! digests of the source artifact and of the candidate as prepared). The
//! directory is written whole through the write protocol (staged, then
//! renamed into place), so a run holds no candidate or a complete one.
//!
//! The candidate may be edited in place to repair it; the manifest keeps
//! the digest it was prepared with, and checks bind the bytes they read.
//! Nothing here sends anything: there is no network and no adapter.
use super::config::{AUDIENCES, mode};
use crate::error::{KbError, Result};
use crate::write::{Op, one_line, unique};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;

pub const SCHEMA: &str = "writfold-delivery/1";
/// The directory of a run that holds its candidates.
pub const DIR: &str = "deliveries";
pub const PAYLOAD: &str = "candidate.md";
pub const MANIFEST: &str = "delivery.json";
/// The largest payload accepted.
const MAX_BYTES: usize = 1 << 20;

pub fn sha(bytes: &[u8]) -> String {
    format!("sha256:{}", crate::index::hex(&Sha256::digest(bytes)))
}

/// Whether `bytes` are a payload: non-empty UTF-8 text of at most
/// [`MAX_BYTES`].
pub(super) fn text_ok(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes.len() <= MAX_BYTES && std::str::from_utf8(bytes).is_ok()
}

/// What `deliver prepare` was asked for.
#[derive(Clone, Debug)]
pub struct Prepare {
    pub mode: String,
    pub from: std::path::PathBuf,
    pub audience: Option<String>,
    pub destination: Option<String>,
    pub run: Option<String>,
    /// `--invocation`: the agent invocation this candidate reports (#149).
    pub invocation: Option<String>,
    /// `--part NAME=FILE`, in order (#188): a bundled candidate. Then
    /// `from` is empty and the parts are the candidate.
    pub parts: Vec<(String, std::path::PathBuf)>,
}

/// A manifest, as written and read back.
#[derive(Clone, Debug)]
pub struct Manifest {
    pub id: String,
    pub run: String,
    pub mode: String,
    pub audience: String,
    pub destination: Option<String>,
    pub source_name: String,
    pub source_digest: String,
    /// The candidate's digest when it was prepared.
    pub prepared: String,
    pub recorded: String,
    /// Its place among the run's candidates of its mode: what decides which candidate is newest.
    pub seq: u64,
    /// The agent invocation it reports, when prepared with `--invocation`.
    pub invocation: Option<String>,
    /// The run's current step when it was prepared with `--invocation`
    /// (#164): `invocation.bound` judges this step, not whichever is
    /// current when the check runs. Always present with an invocation.
    pub step: Option<String>,
    /// A bundled candidate's parts as prepared, in order (#188); empty for
    /// a candidate of one part, whose manifest then has no `parts` key.
    pub parts: Vec<super::parts::Record>,
}

fn manifest_bytes(m: &Manifest, size: usize, rendering: &str) -> Vec<u8> {
    let file = if m.parts.is_empty() {
        PAYLOAD
    } else {
        super::parts::DIR
    };
    let value = json!({
        "schema": SCHEMA,
        "id": m.id,
        "run": m.run,
        "mode": m.mode,
        "audience": m.audience,
        "destination": m.destination,
        "source": {"name": m.source_name, "digest": m.source_digest},
        "candidate": {"file": file, "digest": m.prepared, "bytes": size},
        "rendering": rendering,
        "recorded": m.recorded,
        "seq": m.seq,
    });
    let mut value = value;
    if let (Some(id), Some(map)) = (&m.invocation, value.as_object_mut()) {
        map.insert("invocation".into(), json!(id));
    }
    if let (Some(step), Some(map)) = (&m.step, value.as_object_mut()) {
        map.insert("step".into(), json!(step));
    }
    if let (false, Some(map)) = (m.parts.is_empty(), value.as_object_mut()) {
        let listed: Vec<Value> = (m.parts.iter())
            .map(|p| json!({"name": p.name, "digest": p.digest, "length": p.length}))
            .collect();
        map.insert("parts".into(), Value::Array(listed));
    }
    let mut out = serde_json::to_vec_pretty(&value).unwrap_or_default();
    out.push(b'\n');
    out
}

/// `parts` of a manifest: absent for one part; else each part's name,
/// digest and length, with names and the list well formed.
fn parts_of(value: &Value) -> std::result::Result<Vec<super::parts::Record>, String> {
    let Some(list) = value.get("parts") else {
        return Ok(Vec::new());
    };
    let items = list
        .as_array()
        .filter(|l| !l.is_empty() && l.len() <= super::parts::MAX_PARTS)
        .ok_or("/parts is not a non-empty list")?;
    let mut out: Vec<super::parts::Record> = Vec::new();
    for item in items {
        let name = field(item, "/name")?;
        let digest = field(item, "/digest")?;
        let length = item
            .get("length")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .ok_or("a part has no length")?;
        if !super::parts::is_name(&name) || out.iter().any(|p| p.name == name) {
            return Err(format!("part {name:?} is not a new part name"));
        }
        out.push(super::parts::Record {
            name,
            digest,
            length,
        });
    }
    Ok(out)
}

fn field(value: &Value, pointer: &str) -> std::result::Result<String, String> {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty() && !t.contains(['\n', '\r']))
        .map(str::to_owned)
        .ok_or_else(|| format!("{pointer} is missing or not a one-line string"))
}

/// Read a manifest filed under `run` as candidate `id`.
pub fn parse(text: &str, run: &str, id: &str) -> std::result::Result<Manifest, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("not JSON ({e})"))?;
    if field(&value, "/schema")? != SCHEMA {
        return Err(format!("schema is not {SCHEMA}"));
    }
    let m = Manifest {
        id: field(&value, "/id")?,
        run: field(&value, "/run")?,
        mode: field(&value, "/mode")?,
        audience: field(&value, "/audience")?,
        destination: field(&value, "/destination").ok(),
        source_name: field(&value, "/source/name")?,
        source_digest: field(&value, "/source/digest")?,
        prepared: field(&value, "/candidate/digest")?,
        recorded: field(&value, "/recorded")?,
        seq: value
            .get("seq")
            .and_then(serde_json::Value::as_u64)
            .ok_or("/seq is missing or not a non-negative integer")?,
        invocation: match value.get("invocation") {
            None => None,
            Some(_) => Some(field(&value, "/invocation")?),
        },
        step: match value.get("step") {
            None => None,
            Some(_) => Some(field(&value, "/step")?),
        },
        parts: parts_of(&value)?,
    };
    if m.invocation.is_some() && m.step.is_none() {
        return Err("/step is missing: a candidate naming an invocation records its step".into());
    }
    if m.id != id || m.run != run {
        return Err("its id or run does not match where it is filed".into());
    }
    Ok(m)
}

/// One candidate directory of a run, as found.
pub struct Candidate {
    pub id: String,
    /// KB-relative directory.
    pub dir: String,
    pub manifest: std::result::Result<Manifest, String>,
    /// The payload's current bytes, if readable. A bundled candidate's
    /// are the canonical encoding of its parts ([`super::parts::encode`]),
    /// so its digest is the digest of that.
    pub bytes: Option<Vec<u8>>,
    /// A bundled candidate's parts as the directory holds them now, in
    /// the manifest's order (#188); empty for a candidate of one part.
    pub parts: Vec<super::parts::Held>,
}

impl Candidate {
    /// The file holding the payload; a bundled candidate's is its `parts`
    /// directory.
    pub fn payload_path(&self) -> String {
        match self.parts.is_empty() {
            true => format!("{}/{PAYLOAD}", self.dir),
            false => format!("{}/{}", self.dir, super::parts::DIR),
        }
    }

    /// Whether it is a bundle of named parts.
    pub fn is_bundle(&self) -> bool {
        !self.parts.is_empty()
    }

    /// The part named `name` of a bundle.
    pub fn part(&self, name: &str) -> Option<&super::parts::Held> {
        self.parts.iter().find(|p| p.name == name)
    }

    /// The digest an obligation's receipts and statements are about: its
    /// part's present digest, or the candidate's.
    pub fn scope(&self, part: Option<&str>) -> String {
        match part.and_then(|name| self.part(name)) {
            Some(held) => held.digest(),
            None => self.digest(),
        }
    }

    /// The digest of the current payload (`missing` when unreadable).
    pub fn digest(&self) -> String {
        self.bytes.as_deref().map_or_else(|| "missing".into(), sha)
    }
}

/// Every candidate of the run whose directory is `run_dir`, oldest first.
pub fn list(root: &Path, run_dir: &str, run: &str) -> Vec<Candidate> {
    let base = format!("{run_dir}/{DIR}");
    let Ok(entries) = std::fs::read_dir(root.join(&base)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|id| {
            let dir = format!("{base}/{id}");
            let manifest = crate::files::whole_text(root.join(&dir).join(MANIFEST))
                .map_err(|e| format!("{MANIFEST} unreadable ({e})"))
                .and_then(|t| parse(&t, run, &id));
            let held: Vec<super::parts::Held> = match &manifest {
                Ok(m) => (m.parts.iter())
                    .map(|p| super::parts::Held {
                        name: p.name.clone(),
                        bytes: crate::files::whole(root.join(super::parts::path(&dir, &p.name)))
                            .ok(),
                    })
                    .collect(),
                Err(_) => Vec::new(),
            };
            let bytes = match held.is_empty() {
                true => crate::files::whole(root.join(&dir).join(PAYLOAD)).ok(),
                false => super::parts::whole(&held),
            };
            Candidate {
                id,
                dir,
                manifest,
                bytes,
                parts: held,
            }
        })
        .collect()
}

/// Check the request and plan the candidate directory. Returns the
/// operation and the candidate's ID. `step` is the run's current step,
/// recorded only with `--invocation` (#164).
pub fn plan(
    root: &Path,
    cwd: &Path,
    p: &Prepare,
    (run, step): ((&str, &str), Option<&str>),
    now: i64,
) -> Result<(Op, String)> {
    let (run_id, run_dir) = run;
    let m = mode(root, &p.mode)?;
    let audience = match (&m.audience, &p.audience) {
        (Some((fixed, line)), Some(asked)) if fixed != asked => {
            return Err(KbError::Refused(format!(
                "{} is for audience {fixed} (@{}:{line}); prepare without --audience",
                p.mode, m.source
            )));
        }
        (Some((fixed, _)), _) => fixed.clone(),
        (None, asked) => asked.clone().unwrap_or_else(|| "internal".into()),
    };
    if !AUDIENCES.contains(&audience.as_str()) {
        return Err(KbError::Usage(format!(
            "--audience must be one of {}",
            AUDIENCES.join(", ")
        )));
    }
    let destination = match &p.destination {
        Some(d) => Some(one_line("--destination", d)?),
        None => None,
    };
    let from = cwd.join(&p.from);
    let (files, digest, size, records) = match p.parts.is_empty() {
        true => {
            let bytes = super::read::read_from(cwd, &p.from)?;
            if !text_ok(&bytes) {
                return Err(KbError::Usage(format!(
                    "--from must be a non-empty UTF-8 text file of at most {MAX_BYTES} bytes"
                )));
            }
            let digest = sha(&bytes);
            (
                vec![(PAYLOAD.to_owned(), bytes.clone())],
                digest,
                bytes.len(),
                Vec::new(),
            )
        }
        false => {
            let f = super::parts::read(cwd, p, &m.rendering)?;
            (f.files, f.digest, f.size, f.records)
        }
    };
    let id = unique(now, &digest);
    let manifest = Manifest {
        id: id.clone(),
        run: run_id.to_owned(),
        mode: p.mode.clone(),
        audience,
        destination,
        source_name: match (p.from.as_os_str() == "-", p.parts.is_empty()) {
            (_, false) => super::parts::DIR.into(),
            (true, _) => "-".into(),
            (false, _) => from
                .file_name()
                .map_or_else(|| "source".into(), |n| n.to_string_lossy().into_owned()),
        },
        source_digest: digest.clone(),
        prepared: digest,
        recorded: crate::time::stamp(now),
        seq: super::step::next_seq(root, run_dir, run_id, &p.mode),
        invocation: invoked(root, run, p.invocation.as_deref())?,
        step: p.invocation.as_ref().and(step.map(str::to_owned)),
        parts: records,
    };
    let op = Op::CreateDir {
        path: format!("{run_dir}/{DIR}/{id}"),
        files: files
            .into_iter()
            .chain([(
                MANIFEST.into(),
                manifest_bytes(&manifest, size, &m.rendering),
            )])
            .collect(),
    };
    Ok((op, id))
}

/// `--invocation ID`: an invocation recorded in this run (#149).
fn invoked(
    root: &Path,
    (run_id, run_dir): (&str, &str),
    id: Option<&str>,
) -> Result<Option<String>> {
    let Some(id) = id else {
        return Ok(None);
    };
    let path = crate::agents::invocation::path(run_dir, id);
    match root.join(&path).is_file()
        && (!id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    {
        true => Ok(Some(id.to_owned())),
        false => Err(KbError::Refused(format!(
            "--invocation {id}: run {run_id} has no such invocation; record one with writfold kb agent prepare {}",
            crate::emit::run_arg(run_id)
        ))),
    }
}

pub use super::pick::named as pick;
