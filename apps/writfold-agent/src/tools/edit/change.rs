//! Whole-file `write`, `delete`, `move`, and multi-file `changes` (#1736).
//!
//! One decision before the first write (`plan::plan` via the proved
//! `native::change::admit` and `native::change::cell::admit_cell`), a synced
//! journal line before the first write of any multi-file change and closed
//! after the last, preimage retention in `self.undo` (#1739), and preimage
//! recheck at every write so a torn change stops and names what holds the
//! new text.
mod ops;
mod parse;
mod plan;

use super::create::{publish_beyond, publish_new};
use super::undo::{Preimage, UndoCell};
use super::{Edit, digest, publish};
use crate::journal::change::OpenChange;
use crate::tools::failed;
use ops::{Planned, journal_cells};
use parse::{format_row, op_label, parse_ops, torn_failure};
use std::path::Path;
use writfold_harness::claim::{Claimed, Claims};
use writfold_harness::did::Did;
use writfold_harness::tool::{Call, Coverage, Outcome, Receipt, Status};
use writfold_harness::wants::Act;

/// Whether `args` uses any of the #1736 forms (`write`, `delete`, `move`,
/// or `changes`).
pub(super) fn is_change_form(args: &serde_json::Value) -> bool {
    ["write", "delete", "move", "changes"]
        .iter()
        .any(|key| args.get(key).is_some())
}

/// Delete `file` only if its bytes still hash to `was`, then sync its parent.
pub(in crate::tools) fn remove_checked(
    claimed: &Claimed,
    file: &Path,
    was: &[u8],
) -> Result<(), String> {
    claimed.of(Act::Write)?;
    let now = crate::tools::bytes_of(file).map_err(|why| why.to_string())?;
    if digest(&now) != was {
        return Err("the file changed before removal; nothing was removed".into());
    }
    std::fs::remove_file(file).map_err(|why| why.to_string())?;
    if let Some(dir) = file.parent() {
        std::fs::File::open(dir)
            .and_then(|d| d.sync_all())
            .map_err(|why| why.to_string())?;
    }
    Ok(())
}

impl Edit {
    fn execute_move(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        (src_path, dst_path, src): (&str, &str, &super::Target),
        (dst_place, dst_beyond): (&Path, &Option<std::path::PathBuf>),
        (bytes, src_digest, src_whole): (&[u8], &[u8], bool),
    ) -> Result<Vec<UndoCell>, String> {
        let claimed_dst = claims.path(Act::Write, dst_place)?;
        let claimed_src = claims.path(Act::Write, &src.lands())?;
        let pre = self
            .undo
            .capture_file(&claimed_src, call.id.0, &src.io, src_digest.to_vec());
        match dst_beyond {
            Some(real) => publish_beyond(&claimed_dst, real, bytes)?,
            None => publish_new(&claimed_dst, dst_place, bytes)?,
        }
        remove_checked(&claimed_src, &src.io, src_digest)?;
        self.seen.deleted(call.agent, &src.file);
        if let Ok(canon) = std::fs::canonicalize(dst_place) {
            if src_whole {
                self.seen
                    .wrote_whole(call.agent, &canon, src_digest.to_vec());
            } else {
                self.seen
                    .wrote_splice(call.agent, &canon, src_digest.to_vec());
            }
        }
        let dst_canon =
            std::fs::canonicalize(dst_place).unwrap_or_else(|_| dst_place.to_path_buf());
        Ok(vec![
            UndoCell {
                path: dst_path.to_owned(),
                canonical: dst_canon,
                preimage: Preimage::Absent,
                after_digest: Some(src_digest.to_vec()),
            },
            UndoCell {
                path: src_path.to_owned(),
                canonical: src.file.clone(),
                preimage: pre,
                after_digest: None,
            },
        ])
    }

    fn execute_overwrite(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        (path, target, was, after, new_digest, whole): (
            &str,
            &super::Target,
            &[u8],
            &[u8],
            &[u8],
            bool,
        ),
    ) -> Result<UndoCell, String> {
        let claimed = claims.path(Act::Write, &target.lands())?;
        let pre = self
            .undo
            .capture_file(&claimed, call.id.0, &target.io, was.to_vec());
        publish(&claimed, call.id.0, &target.io, after, was)?;
        if whole {
            self.seen
                .wrote_whole(call.agent, &target.file, new_digest.to_vec());
        } else {
            self.seen
                .wrote_splice(call.agent, &target.file, new_digest.to_vec());
        }
        Ok(UndoCell {
            path: path.to_owned(),
            canonical: target.file.clone(),
            preimage: pre,
            after_digest: Some(new_digest.to_vec()),
        })
    }

    fn execute_create(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        (path, place, beyond, after, new_digest): (
            &str,
            &Path,
            &Option<std::path::PathBuf>,
            &[u8],
            &[u8],
        ),
    ) -> Result<Option<UndoCell>, String> {
        let claimed = claims.path(Act::Write, place)?;
        match beyond {
            Some(real) => publish_beyond(&claimed, real, after)?,
            None => publish_new(&claimed, place, after)?,
        }
        Ok(std::fs::canonicalize(place).ok().map(|canon| {
            self.seen
                .wrote_whole(call.agent, &canon, new_digest.to_vec());
            UndoCell {
                path: path.to_owned(),
                canonical: canon,
                preimage: Preimage::Absent,
                after_digest: Some(new_digest.to_vec()),
            }
        }))
    }

    fn execute_delete(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        path: &str,
        target: &super::Target,
        was: &[u8],
    ) -> Result<UndoCell, String> {
        let claimed = claims.path(Act::Write, &target.lands())?;
        let pre = self
            .undo
            .capture_file(&claimed, call.id.0, &target.io, was.to_vec());
        remove_checked(&claimed, &target.io, was)?;
        self.seen.deleted(call.agent, &target.file);
        Ok(UndoCell {
            path: path.to_owned(),
            canonical: target.file.clone(),
            preimage: pre,
            after_digest: None,
        })
    }

    /// Execute one planned operation with preimage retention, recheck, and view update.
    fn execute_one(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        op: &Planned,
    ) -> Result<Vec<UndoCell>, String> {
        match op {
            Planned::Splice {
                path,
                target,
                was,
                after,
                new_digest,
                ..
            } => Ok(vec![self.execute_overwrite(
                call,
                claims,
                (path, target, was, after, new_digest, false),
            )?]),
            Planned::WriteOver {
                path,
                target,
                was,
                after,
                new_digest,
                ..
            } => Ok(vec![self.execute_overwrite(
                call,
                claims,
                (path, target, was, after, new_digest, true),
            )?]),
            Planned::Create {
                path,
                place,
                beyond,
                after,
                new_digest,
                ..
            }
            | Planned::WriteNew {
                path,
                place,
                beyond,
                after,
                new_digest,
                ..
            } => Ok(self
                .execute_create(call, claims, (path, place, beyond, after, new_digest))?
                .into_iter()
                .collect()),
            Planned::Delete { path, target, was } => {
                Ok(vec![self.execute_delete(call, claims, path, target, was)?])
            }
            Planned::Move {
                src_path,
                dst_path,
                src,
                dst_place,
                dst_beyond,
                bytes,
                digest: src_digest,
                src_whole,
                ..
            } => self.execute_move(
                call,
                claims,
                (src_path, dst_path, src),
                (dst_place, dst_beyond),
                (bytes, src_digest, *src_whole),
            ),
        }
    }

    /// Execute `write`, `delete`, `move`, or multi-file `changes` (#1736).
    pub(super) fn apply_change(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        args: &serde_json::Value,
    ) -> Outcome {
        let ops = match parse_ops(call, args) {
            Ok(ops) => ops,
            Err(why) => return failed(why),
        };
        let planned = match self.plan(call, claims, ops) {
            Ok(planned) => planned,
            Err(why) => return failed(why),
        };
        let cells = journal_cells(&planned);
        let multi = cells.len() > 1;
        if multi {
            let open = OpenChange {
                call: call.id,
                agent: call.agent,
                cells,
            };
            if let Err(why) = self.seen.journal_change_open(&open) {
                return failed(format!("change journal failed before any write: {why}"));
            }
        }
        let mut done_names: Vec<String> = Vec::new();
        let mut undo_cells = Vec::new();
        let mut rows = String::new();
        for (idx, op) in planned.iter().enumerate() {
            match self.execute_one(call, claims, op) {
                Ok(cells) => undo_cells.extend(cells),
                Err(why) => {
                    self.undo.record_edit(call.id.0, call.agent, undo_cells);
                    if multi {
                        #[expect(
                            clippy::let_underscore_must_use,
                            reason = "best-effort close of torn change journal line"
                        )]
                        let _ = self.seen.journal_change_closed(call.id);
                    }
                    return torn_failure(&done_names, &planned, idx, &why);
                }
            }
            done_names.push(op_label(op));
            rows.push_str(&format_row(op));
        }
        self.undo.record_edit(call.id.0, call.agent, undo_cells);
        if multi && let Err(why) = self.seen.journal_change_closed(call.id) {
            return failed(format!(
                "changed {} files, but closing the journal line failed: {why}\n{rows}",
                planned.len()
            ));
        }
        let count = planned.len();
        let head = if count == 1 {
            "changed 1 file\n".to_owned()
        } else {
            format!("changed {count} files\n")
        };
        let source = (count == 1).then(|| format!("{}@worktree#L1", op_label(&planned[0])));
        Outcome {
            pictures: Vec::new(),
            did: vec![Did::Edited {
                places: u64::try_from(count).unwrap_or(u64::MAX),
            }],
            status: Status::Ok,
            text: format!("{head}{rows}"),
            receipt: Receipt {
                record: None,
                source,
                coverage: Coverage::Unknown,
                lines: None,
            },
        }
    }
}
