//! The pin written with a splice ([`super::pin`]): each gate the spliced
//! closures name that no earlier pin names, at its definition digest now;
//! on the run's first pin, the required file's digest and lock list.
use super::Loaded;
use super::pin::{self, Pin, RequiredPin};
use super::splice::Planned;
use crate::error::Result;
use crate::write::Op;
use crate::{runs, time};
use sha2::{Digest, Sha256};
use std::path::Path;

/// A gate's definition digest now: a gate definition's digest; for a
/// delivery, the mode file's digest (or `builtin:<mode>`) followed by each
/// mode gate's digest. `None` when it does not load.
pub fn definition_now(root: &Path, top: Option<&Path>, gate: &str) -> Option<String> {
    if let Some(id) = gate.strip_prefix(super::agent_pins::PREFIX) {
        return super::agent_pins::closure_now(root, top, id);
    }
    if let Some(name) = crate::deliver::step::posted_of(gate) {
        return Some(format!("posted:{name}"));
    }
    if let Some(name) = crate::deliver::step::mode_of(gate) {
        let mode = crate::deliver::mode::mode(root, name).ok()?;
        let own = match crate::files::bytes(root.join(&mode.source)) {
            Ok(bytes) => format!("sha256:{}", crate::hex::hex(&Sha256::digest(&bytes))),
            Err(_) => format!("builtin:{name}"),
        };
        let gates: Vec<&str> = mode.gates.iter().map(|d| d.digest.as_str()).collect();
        return Some(
            std::iter::once(own.as_str())
                .chain(gates)
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    crate::gate::def::find_repository(root, top, gate)
        .ok()
        .map(|d| d.digest)
}

/// The required file as a pin records it.
pub(super) fn required(root: &Path, loaded: &Loaded) -> Result<RequiredPin> {
    let repo = (loaded.subject.as_ref()).map(|s| (s.top.as_path(), s.name.as_str()));
    let r = super::required::find(root, repo)?;
    Ok(RequiredPin {
        source: r.source.clone().unwrap_or_else(|| {
            format!(
                "{}/{}.toml",
                super::template::DIR,
                super::template::RESERVED
            )
        }),
        digest: r.digest.clone().unwrap_or_else(|| "absent".into()),
        unskippable: r.unskippable,
    })
}

/// The pin op to write before `covers` (the splice files' names), or
/// `None` when a pin left by an interrupted write is reused.
/// `heal_set` forces a new `"set"` pin covering only the missing splices of
/// an interrupted `plan set` (#1812).
pub(super) fn op(
    root: &Path,
    loaded: &Loaded,
    planned: &[Planned],
    covers: Vec<String>,
    now: i64,
    heal_set: bool,
) -> Result<Option<Op>> {
    let run_dir = runs::dir(&loaded.rec);
    let (pins, _) = pin::read(root, &run_dir, &loaded.rec.id);
    let top = loaded.subject.as_ref().map(|s| s.top.as_path());
    // A leftover of an interrupted write is compared, not counted as earlier.
    let prior = match !heal_set && pin::leftover(root, &pins) {
        true => &pins[..pins.len() - 1],
        false => &pins[..],
    };
    let earlier: Vec<&str> = (prior.iter())
        .flat_map(|p| p.gates.iter().map(|(g, _)| g.as_str()))
        .collect();
    let mut gates: Vec<(String, String)> = Vec::new();
    let named = (planned.iter())
        .flat_map(|p| p.closure.all())
        .flat_map(|t| t.steps.iter())
        .flat_map(|s| s.gates.iter());
    // A mode's agent joins as `agent:<id>` (#161).
    for gate in &super::agent_pins::with_agents(root, named) {
        if earlier.contains(&gate.as_str()) || gates.iter().any(|(g, _)| g == gate) {
            continue;
        }
        let now = definition_now(root, top, gate).unwrap_or_else(|| "undefined".into());
        gates.push((gate.clone(), now));
    }
    let first = !heal_set && prior.is_empty();
    let new = Pin {
        path: String::new(),
        seq: 0,
        kind: if heal_set || !loaded.graph.planned() {
            "set"
        } else {
            "use"
        }
        .into(),
        covers,
        required: if first {
            Some(required(root, loaded)?)
        } else {
            None
        },
        gates,
        recorded: time::stamp(now),
        steps: Vec::new(),
        reason: None,
        by: None,
        author: None,
    };
    let taken = pin::max_seq(root, &run_dir);
    let chosen = if heal_set {
        let mut p = new;
        p.seq = pins.iter().map(|x| x.seq).max().unwrap_or(0).max(taken) + 1;
        Some(p)
    } else {
        pin::next(root, &pins, new, taken)?
    };
    Ok(chosen.map(|p| {
        let bytes = pin::bytes(&loaded.rec.id, &p);
        Op::Create {
            path: pin::path(&run_dir, p.seq, &bytes),
            bytes,
        }
    }))
}

/// Filter `full` (what `plan set` would write) to the missing splices of a
/// partial `plan set`, refusing if any already-written root splice disagrees
/// or the missing set does not match `loaded.graph.part.missing` (#1812).
pub(super) fn heal_splices(loaded: &Loaded, full: Vec<Planned>) -> Result<Vec<Planned>> {
    let mut missing = Vec::new();
    let mut missing_names = Vec::new();
    let roots: Vec<_> = loaded
        .graph
        .splices
        .iter()
        .filter(|(_, s, _)| s.parent.is_empty())
        .collect();
    for p in full {
        let name = format!("splice-{}.{}.json", p.closure.top.name, p.ordinal);
        if let Some((_, existing, _)) = roots.iter().find(|(_, s, _)| s.ordinal == p.ordinal) {
            if existing.template != p.closure.top.name || existing.digest != p.closure.top.digest {
                return Err(crate::error::KbError::Refused(
                    loaded.graph.part.refusal(&loaded.rec.id),
                ));
            }
        } else {
            missing_names.push(name);
            missing.push(p);
        }
    }
    if missing_names.is_empty()
        || missing_names.len() != loaded.graph.part.missing.len()
        || !missing_names
            .iter()
            .all(|n| loaded.graph.part.missing.contains(n))
    {
        return Err(crate::error::KbError::Refused(
            loaded.graph.part.refusal(&loaded.rec.id),
        ));
    }
    Ok(missing)
}
