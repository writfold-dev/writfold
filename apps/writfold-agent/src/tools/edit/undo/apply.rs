//! Cell admission via `native::change::cell::admit_cell` and atomic restore
//! for `/undo` (#1739, #1737).
use super::{Preimage, UndoCell, digest_u64};
use crate::seen::{Seen, digest};
use crate::tools::edit::hex;
use writfold_core::native::change::Held;
use writfold_core::native::change::cell::{
    CellAdmit, CellRefusal, CellStanding, CellWant, Rule, admit_cell,
};
use writfold_harness::claim::Claimed;
use writfold_harness::id::AgentId;

/// Check one cell's standing against the post-edit digest using `admit_cell`.
pub(super) fn admit_undo_cell(cell: &UndoCell) -> Result<(), String> {
    let (want, rule, standing) = match &cell.after_digest {
        Some(expected) => {
            let want = CellWant::Digest(digest_u64(expected));
            let rule = match cell.preimage {
                Preimage::Absent => Rule::Delete,
                _ => Rule::Put,
            };
            let standing = match std::fs::read(&cell.canonical) {
                Ok(bytes) => {
                    let now = digest(&bytes);
                    if now == *expected {
                        CellStanding::Stands {
                            digest: digest_u64(&now),
                            held: Held::Whole(0),
                            generation: 0,
                        }
                    } else {
                        CellStanding::Moved
                    }
                }
                Err(why) if why.kind() == std::io::ErrorKind::NotFound => CellStanding::Absent,
                Err(_) => CellStanding::Unknown,
            };
            (want, rule, standing)
        }
        None => {
            let standing = if cell.canonical.symlink_metadata().is_ok() {
                CellStanding::Moved
            } else {
                CellStanding::Absent
            };
            (CellWant::Absent, Rule::Put, standing)
        }
    };
    match admit_cell(true, want, rule, standing) {
        CellAdmit::Admit => Ok(()),
        CellAdmit::Refused(why) => Err(undo_refusal(&cell.path, why)),
    }
}

fn undo_refusal(path: &str, why: CellRefusal) -> String {
    match why {
        CellRefusal::Stale | CellRefusal::Exists => format!(
            "refused: cannot undo: {path} was modified after that change; nothing was changed"
        ),
        CellRefusal::Missing => format!(
            "refused: cannot undo: {path} is no longer present as that change left it; nothing was changed"
        ),
        CellRefusal::Unknown => {
            format!("refused: cannot undo: {path} could not be read; nothing was changed")
        }
        CellRefusal::OutOfScope | CellRefusal::Lost | CellRefusal::NotWhole => format!(
            "refused: cannot undo: {path} cannot be admitted ({why:?}); nothing was changed"
        ),
    }
}

pub(super) fn apply_undo_cell(
    claimed: &Claimed,
    cell: &UndoCell,
    agent: AgentId,
    seen: &Seen,
) -> Result<(), String> {
    claimed.of(writfold_harness::wants::Act::Write)?;
    match &cell.preimage {
        Preimage::Absent => {
            std::fs::remove_file(&cell.canonical).map_err(|why| format!("{}: {why}", cell.path))?;
            if let Some(dir) = cell.canonical.parent() {
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "best-effort parent dir sync after undo delete"
                )]
                let _ = std::fs::File::open(dir).and_then(|d| d.sync_all());
            }
            seen.deleted(agent, &cell.canonical);
            Ok(())
        }
        Preimage::HardLink { slot, digest: old }
        | Preimage::Copy {
            slot, digest: old, ..
        } => {
            let bytes = std::fs::read(slot).map_err(|why| format!("{}: {why}", cell.path))?;
            if let Some(dir) = cell.canonical.parent() {
                std::fs::create_dir_all(dir).map_err(|why| format!("{}: {why}", cell.path))?;
            }
            writfold_runtime::fs::replace(
                &cell.canonical,
                &bytes,
                writfold_runtime::fs::Keep::Durable,
            )
            .map_err(|why| format!("{}: {why}", cell.path))?;
            seen.wrote_whole(agent, &cell.canonical, old.clone());
            Ok(())
        }
        Preimage::Dropped => Err(format!("refused: preimage for {} was dropped", cell.path)),
    }
}

pub(super) fn format_restored(cell: &UndoCell) -> String {
    match &cell.preimage {
        Preimage::Absent => format!("  {}   removed (was created)", cell.path),
        Preimage::HardLink { digest, .. } | Preimage::Copy { digest, .. } => {
            format!("  {}   restored sha256 {}", cell.path, hex(digest))
        }
        Preimage::Dropped => format!("  {}   dropped", cell.path),
    }
}
