//! The declared outputs of a gate, bound writable over what is read-only,
//! and after them again, read-only, every kept place an output holds: an
//! output never makes the KB, a Git directory or `.writfold/` writable
//! (#1518). An output that lies inside such a place stays writable, as a
//! gate's artifacts must.
use super::{Held, Spec};
use crate::contain::{gitdir, own};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The places of `spec` that an output of it is, or holds.
fn kept_in(spec: &Spec<'_>) -> Vec<PathBuf> {
    let folders = std::iter::once(spec.tree).chain(spec.more.work.iter().map(PathBuf::as_path));
    let of = |folder: &Path| {
        let named = [folder.join(".git"), folder.join(".writfold")];
        named.into_iter().chain(gitdir::outside(folder))
    };
    let kept = (folders.flat_map(of))
        .chain(std::iter::once(spec.kb.to_owned()))
        .chain(gitdir::holding(spec.kb))
        .chain(spec.more.keep.iter().cloned());
    kept.filter_map(|place| std::fs::canonicalize(place).ok())
        .filter(|place| spec.outputs.iter().any(|out| place.starts_with(out)))
        .collect()
}

/// Bind the outputs, then keep what they hold. Each is bound as it was
/// judged, or the command does not run ([`Held`]).
pub(super) fn bind(cmd: &mut Command, held: &mut Held, spec: &Spec<'_>) {
    for place in spec.outputs {
        held.bind(cmd, "--bind", place);
    }
    let kept = kept_in(spec);
    for folder in own::pinned(&kept, spec.outputs) {
        held.bind(cmd, "--bind", &folder);
    }
    for place in &kept {
        held.keep(cmd, place);
    }
}
