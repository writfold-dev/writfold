//! Read the cited file, not the run's present directory winner. All checks
//! here are local to the historical reader, not receipt admission.
use super::{Keys, Query, Read, digest, inputs, reference};
use crate::catalog::source::duplicate_key;
use crate::gate::{receipt, repos, retain};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use writfold_core::exit_binding::{ExitReceipt, ReferencePin};
use writfold_domain::GitObjectId;

/// Compare the raw spelling before any Path operation can normalize it.
fn filename<'a>(q: &Query, path: &'a str) -> Option<&'a str> {
    let rp = crate::layout::split_run_path(path)?;
    if rp.id != q.run || matches!(rp.id, "" | "." | "..") || !super::relative(path) {
        return None;
    }
    let name = rp.rest.strip_prefix(receipt::DIR)?.strip_prefix('/')?;
    let stem = name.strip_suffix(".json")?;
    let suffix = stem.strip_prefix(&q.gate)?.strip_prefix('-')?;
    (!suffix.is_empty()
        && stem
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.')))
    .then_some(name)
}

/// The immutable --at tree omits links. Also reject links in any component
/// when reading an on-disk fixture, including directories above retained files.
fn directory(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

fn run_path(root: &Path, id: &str) -> std::path::PathBuf {
    root.join(crate::runs::dir_of(root, id))
}

fn text(root: &Path, q: &Query, name: &str) -> Read<String> {
    let runs = root.join("runs");
    let run = run_path(root, &q.run);
    let gates = run.join(receipt::DIR);
    let path = gates.join(name);
    if !directory(&runs) || !directory(&run) || !directory(&gates) {
        return Err("receipt-missing");
    }
    if let Some(parent) = run.parent()
        && parent != runs
        && !directory(parent)
    {
        return Err("receipt-missing");
    }
    let metadata = fs::symlink_metadata(&path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "receipt-missing",
        _ => "receipt-invalid",
    })?;
    if !metadata.is_file() {
        return Err("receipt-invalid");
    }
    match crate::files::text(path) {
        Ok(text) => Ok(text),
        Err(_) => Err("receipt-invalid"),
    }
}

fn retained(run: &Path, stem: &str, files: &[retain::Retained]) -> bool {
    let dir = run.join(retain::DIR);
    files.is_empty()
        || (directory(&dir)
            && directory(&dir.join(stem))
            && retain::intact(run, stem, files).is_ok())
}

fn pattern(s: &str) -> bool {
    let bare = s.strip_prefix('!').unwrap_or(s);
    repos::well_formed(s) && !bare.is_empty() && !bare.starts_with('/') && !bare.contains('\\')
}

pub(super) fn scope_key(scope: &Value, keys: &mut Keys) -> Read<u64> {
    let patterns = scope.as_array().ok_or("scope-invalid")?;
    if patterns.is_empty() || !patterns.iter().all(|p| p.as_str().is_some_and(pattern)) {
        return Err("scope-invalid");
    }
    Ok(keys.key(&receipt::canonical(&json!(["scope", scope]))))
}

pub(super) fn read(
    root: &Path,
    q: &Query,
    path: &str,
    witness: &Value,
    keys: &mut Keys,
) -> Read<ExitReceipt> {
    let name = filename(q, path).ok_or("reference-invalid")?;
    let text = text(root, q, name)?;
    let Ok(r) = receipt::parse(&text, &q.run, name) else {
        return Err("receipt-invalid");
    };
    // The /1 reader withholds the key for a duplicate anywhere in the object.
    if r.repository_key.is_none() && duplicate_key(&text).is_some() {
        return Err("receipt-duplicate-key");
    }
    let repository = r
        .repository_key
        .as_deref()
        .filter(|s| digest(s))
        .ok_or("repository-invalid")?;
    if !digest(&r.scope) || !digest(&r.definition) || r.commit.parse::<GitObjectId>().is_err() {
        return Err("receipt-invalid");
    }
    let run = run_path(root, &q.run);
    let stem = name.strip_suffix(".json").ok_or("reference-invalid")?;
    Ok(ExitReceipt {
        candidate_count: 1,
        intact: true,
        retained_intact: r.retention_names().is_some() && retained(&run, stem, &r.retained),
        run: keys.key(&r.run),
        gate: keys.key(&r.gate),
        mechanical: r.class == "mechanical",
        record_subject: r.record.is_some(),
        cross_repo_scope: r.patterns.iter().any(|p| repos::entry(p).is_some()),
        pin: ReferencePin {
            reference: reference(q, path),
            digest: keys.key(&r.digest),
        },
        repository: keys.key(repository),
        scope: scope_key(&json!(r.patterns), keys)?,
        definition: r.definition.into_bytes(),
        subject: r.scope.into_bytes(),
        outcome: r.outcome,
        inputs: inputs::join(witness, &r.premises, keys)?,
    })
}
