//! Prospective loop-exit bindings (#429). Only `gate run` and `plan again`
//! read this inventory. An unavailable binding never affects the judgment.
mod inventory;

use super::def::Definition;
use super::status::Judged;
use super::{receipt, repos, retain, subject};
pub(crate) use inventory::Inventory;
use inventory::regular;
use serde_json::{Value, json};
use std::path::Path;
use writfold_core::exit_capture::{self, Command, Filing, Subject};

fn command(d: &Definition, record: bool) -> Command {
    Command {
        mechanical: d.class == "mechanical",
        subject: if d.on_candidate() {
            Subject::Delivery
        } else if record {
            Subject::Record
        } else {
            Subject::Repository
        },
        stores: d.scope.iter().filter(|p| repos::entry(p).is_some()).count(),
        // One declaration in a call. Its exact ordered scope has index zero.
        scope: 0,
    }
}

/// Before invocation, not after the command can change the clone's config.
pub(super) fn repository_key(
    root: &Path,
    subject: &subject::Subject,
    d: &Definition,
    record: bool,
) -> Option<String> {
    let inventory = Inventory::read(root, subject)?;
    regular_definition(d).then_some(())?;
    let key = exit_capture::repository_key(&command(d, record), &inventory.candidates)?;
    inventory.keys.get(key).cloned()
}

fn regular_definition(d: &Definition) -> bool {
    let dir = &d.dir;
    regular(&dir.join(format!("{}.toml", d.id)))
        && d.instructions
            .as_ref()
            .is_none_or(|i| regular(&dir.join(&i.path)))
        && d.files.iter().all(|(p, _)| regular(&dir.join(p)))
        && d.inputs
            .iter()
            .all(|i| i.members.iter().all(|(p, _)| regular(&dir.join(p))))
}

/// Only check file kinds here. The receipt digest, retention check, premise
/// pins and definition all come from the reads that made this judgment.
fn regular_sources(root: &Path, j: &Judged<'_>) -> Option<()> {
    let (file, r) = j.receipt?;
    let rp = crate::layout::split_run_path(&file.path)?;
    if rp.id != r.run {
        return None;
    }
    let dir = rp.dir;
    let stem = file.name.strip_suffix(".json")?;
    if file.path != format!("{dir}/{}/{}", receipt::DIR, file.name)
        || !regular(&root.join(&file.path))
        || !regular_definition(&j.definition)
    {
        return None;
    }
    for retained in &r.retained {
        regular(&root.join(retain::path(dir, stem, &retained.name))).then_some(())?;
    }
    for premise in &j.premises.judged {
        if let crate::plan::premise::Now::At { path, .. } = &premise.now {
            regular(&root.join(path)).then_some(())?;
        }
    }
    Some(())
}

impl Inventory {
    /// One path and one verified pin, both from the selected filing. There
    /// is deliberately no inventory of alternative receipts to fall back to.
    pub(crate) fn witness(&self, root: &Path, j: &Judged<'_>, evidence: &str) -> Option<Value> {
        let (file, r) = j.receipt?;
        let d = &j.definition;
        let recorded = r.repository_key.as_ref()?;
        // The self-digest covers what the receipt says, not whether that
        // command and its inventory match the definition we just judged.
        if r.argv != d.argv
            || r.workdir != d.workdir
            || r.timeout_seconds != d.timeout_seconds
            || r.unknown_exit != d.unknown_exit
            || r.retention_names()? != d.retain.iter().map(String::as_str).collect()
        {
            return None;
        }
        let selected = Filing {
            mechanical: r.class == "mechanical",
            subject: if r.record.is_some() {
                Subject::Record
            } else {
                Subject::Repository
            },
            scope: usize::from(r.patterns != d.scope),
            key: self.keys.iter().position(|k| k == recorded),
            evidence: j.selected?,
            path: 0,
            pin: 0,
        };
        let exit_capture::Witness {
            key,
            path: 0,
            pin: 0,
        } = exit_capture::capture_exit(
            &command(d, false),
            &self.candidates,
            j.standing,
            Some(&selected),
        )?
        else {
            return None;
        };
        regular_sources(root, j)?;
        if file.path != evidence {
            return None;
        }
        Some(json!({
            "receipt": r.digest,
            "repository_key": self.keys.get(key)?,
            "definition": d.digest,
            "scope": d.scope,
            "premises": d.premise_order,
        }))
    }
}
