//! Helpers and types for multi-file change planning: standing classification,
//! refusal formatting, filesystem device checks, and journal cell projection (#1736).
use super::super::{Target, hex};
use crate::journal::change::CellDigest;
use crate::seen::{AgentView, LostWhy};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use writfold_core::native::change::{Refusal, Standing};
use writfold_core::native::splice::batch::Replace;

/// One parsed operation in an `edit` call.
pub(super) enum FileOp {
    Splice { path: String, edits: Vec<Replace> },
    Create { path: String, text: String },
    Write { path: String, text: String },
    Delete { path: String },
    Move { src: String, dst: String },
}

/// One resolved, admitted operation ready to execute in order.
pub(super) enum Planned {
    Splice {
        path: String,
        target: Target,
        was: Vec<u8>,
        after: Vec<u8>,
        new_digest: Vec<u8>,
        places: usize,
    },
    Create {
        path: String,
        place: PathBuf,
        beyond: Option<PathBuf>,
        after: Vec<u8>,
        new_digest: Vec<u8>,
    },
    WriteNew {
        path: String,
        place: PathBuf,
        beyond: Option<PathBuf>,
        after: Vec<u8>,
        new_digest: Vec<u8>,
    },
    WriteOver {
        path: String,
        target: Target,
        was: Vec<u8>,
        after: Vec<u8>,
        new_digest: Vec<u8>,
    },
    Delete {
        path: String,
        target: Target,
        was: Vec<u8>,
    },
    Move {
        src_path: String,
        dst_path: String,
        src: Target,
        dst_place: PathBuf,
        dst_beyond: Option<PathBuf>,
        bytes: Vec<u8>,
        digest: Vec<u8>,
        src_whole: bool,
    },
}

#[derive(Clone)]
pub(super) struct Meta {
    pub path: String,
    pub verb: &'static str,
    pub lost: Option<LostWhy>,
}

pub(super) fn dev_of_ancestor(path: &Path) -> Option<u64> {
    let mut cur = Some(path);
    while let Some(at) = cur {
        if let Ok(meta) = std::fs::metadata(at) {
            return Some(meta.dev());
        }
        cur = at.parent();
    }
    None
}

pub(super) fn standing_of(view: &AgentView, now: &[u8], generation: u64) -> Standing {
    if now.is_empty() {
        return Standing::Unknown;
    }
    if let AgentView::Had(rec) = view
        && rec.digest != now
    {
        return Standing::Moved;
    }
    Standing::Stands {
        held: view.to_change_held(),
        generation,
    }
}

pub(super) fn lost_of(view: &AgentView) -> Option<LostWhy> {
    match view {
        AgentView::Lost(why) => Some(*why),
        _ => None,
    }
}

pub(super) fn refusal_text(why: Refusal, meta: &Meta) -> String {
    let path = &meta.path;
    match why {
        Refusal::Empty => "error: `changes` is empty; list the changes".into(),
        Refusal::Duplicate => {
            format!("refused: {path} is named more than once in this call; nothing was changed")
        }
        Refusal::Unknown => {
            format!("refused: the standing of {path} could not be read; nothing was changed")
        }
        Refusal::Exists => format!("refused: {path} already exists; nothing was changed"),
        Refusal::Missing => format!("refused: {path} does not exist; nothing was changed"),
        Refusal::Lost => meta.lost.unwrap_or(LostWhy::Unreadable).refusal(path),
        Refusal::Stale => format!(
            "refused: {path} changed since you last read or wrote it, and not by a call of yours; nothing was changed; next: read {path}"
        ),
        Refusal::NotWhole if meta.verb == "delete" => format!(
            "refused: {path} was not read whole by you, and `delete` removes all of it; nothing was changed\nnext: read {path}"
        ),
        Refusal::NotWhole => format!(
            "refused: {path} was not read whole by you, and `{}` replaces all of it; nothing was changed\nnext: read {path}, or use before/after",
            meta.verb
        ),
    }
}

fn cell_entry(
    path: &str,
    canonical: &Path,
    before: Option<&[u8]>,
    after: Option<&[u8]>,
    whole: bool,
) -> CellDigest {
    CellDigest {
        path: path.to_owned(),
        canonical: canonical.display().to_string(),
        before: before.map(hex),
        after: after.map(hex),
        whole,
    }
}

fn push_cells(cells: &mut Vec<CellDigest>, op: &Planned) {
    match op {
        Planned::Splice {
            path,
            target,
            was,
            new_digest,
            ..
        } => {
            cells.push(cell_entry(
                path,
                &target.file,
                Some(was),
                Some(new_digest),
                false,
            ));
        }
        Planned::Create {
            path,
            place,
            new_digest,
            ..
        }
        | Planned::WriteNew {
            path,
            place,
            new_digest,
            ..
        } => {
            cells.push(cell_entry(path, place, None, Some(new_digest), true));
        }
        Planned::WriteOver {
            path,
            target,
            was,
            new_digest,
            ..
        } => {
            cells.push(cell_entry(
                path,
                &target.file,
                Some(was),
                Some(new_digest),
                true,
            ));
        }
        Planned::Delete { path, target, was } => {
            cells.push(cell_entry(path, &target.file, Some(was), None, false));
        }
        Planned::Move {
            src_path,
            dst_path,
            src,
            dst_place,
            digest,
            src_whole,
            ..
        } => {
            // Target written first, source removed second (`move_keeps_bytes`).
            cells.push(cell_entry(
                dst_path,
                dst_place,
                None,
                Some(digest),
                *src_whole,
            ));
            cells.push(cell_entry(src_path, &src.file, Some(digest), None, false));
        }
    }
}

/// Journal cells (digests before/after, no bytes) for a planned change.
pub(super) fn journal_cells(planned: &[Planned]) -> Vec<CellDigest> {
    let mut cells = Vec::new();
    for op in planned {
        push_cells(&mut cells, op);
    }
    cells
}
