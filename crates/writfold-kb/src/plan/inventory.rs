//! One read supplies both the policy in force and the raw hashes bound by a
//! revision. Sequence chooses a prefix; only then are its file names sorted.
use super::pin::{self, Pin};
use crate::gate::receipt::{canonical, sha};
use crate::write::atomic::digest;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path};

mod coverage;
mod shape;
#[cfg(test)]
mod tests;

#[derive(Default)]
pub struct Inventory {
    pub pins: Vec<Pin>,
    raw: Vec<(String, String)>,
}

/// A missing directory is empty. A link (including a dangling one) or a
/// listing fault must not turn a policy history into an empty prefix.
fn directory(root: &Path, rel: &str) -> Result<Option<fs::ReadDir>, String> {
    let mut dir = root.to_path_buf();
    for part in Path::new(rel).components() {
        let Component::Normal(name) = part else {
            return Err(format!("not a KB-relative directory: {rel:?}"));
        };
        dir.push(name);
        match fs::symlink_metadata(&dir) {
            Ok(m) if m.is_dir() => {}
            Ok(_) => return Err(format!("not a regular directory: {dir:?}")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("cannot inspect {dir:?} ({e})")),
        }
    }
    fs::read_dir(dir)
        .map(Some)
        .map_err(|e| format!("cannot list {rel:?} ({e})"))
}

pub fn read(root: &Path, run_dir: &str, run: &str) -> Result<Inventory, String> {
    let rel = format!("{run_dir}/{}", pin::DIR);
    let Some(entries) = directory(root, &rel)? else {
        return Ok(Inventory::default());
    };
    let mut ordered = BTreeMap::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("cannot list {rel:?} ({e})"))?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|name| format!("non-UTF-8 file name {name:?} in {rel:?}"))?;
        let path = format!("{rel}/{name}");
        if !entry
            .file_type()
            .map_err(|e| format!("cannot inspect {path:?} ({e})"))?
            .is_file()
        {
            return Err(format!("not a regular file: {path:?}"));
        }
        // An interrupted atomic write may leave its private staging file.
        if name.starts_with(".writfold-kb-") && name.ends_with(".tmp") {
            continue;
        }
        if !name.starts_with("pin-") || !name.ends_with(".json") {
            return Err(format!("unexpected policy file {path:?}"));
        }
        let raw =
            fs::read_to_string(entry.path()).map_err(|e| format!("cannot read {path:?} ({e})"))?;
        let pin = pin::parse_strict(&raw, run, &path).map_err(|e| format!("{path:?}: {e}"))?;
        let hex = digest(raw.as_bytes());
        if pin::path_for_digest(run_dir, pin.seq, &hex) != path || !shape::valid(&pin) {
            return Err(format!("invalid pin or file name: {path:?}"));
        }
        let pair = (name, hex);
        if ordered.insert(pin.seq, (pin, pair)).is_some() {
            return Err(format!("duplicate policy sequence at {path:?}"));
        }
    }
    if (1..)
        .zip(ordered.keys())
        .any(|(seq, actual)| seq != *actual)
    {
        return Err(format!("missing policy sequence in {rel:?}"));
    }
    let (pins, raw) = ordered.into_values().unzip();
    Ok(Inventory { pins, raw })
}

impl Inventory {
    /// Ordinary events are cumulative through this epoch. The previous
    /// revision binds earlier decisions, never today's live definitions.
    pub fn parent(
        &self,
        run: &str,
        tip: Option<&str>,
        events: &[(String, String)],
        cut: usize,
    ) -> Option<String> {
        let mut policy: Vec<_> = self.raw.get(..cut)?.iter().collect();
        policy.sort_unstable();
        let mut by_name = BTreeMap::new();
        for (name, text) in events {
            if by_name.insert(name, digest(text.as_bytes())).is_some() {
                return None;
            }
        }
        let ordinary: Vec<_> = by_name.into_iter().collect();
        let value = serde_json::json!(["writfold:plan-parent:1", run, tip, ordinary, policy]);
        Some(sha(canonical(&value).as_bytes()))
    }
}
