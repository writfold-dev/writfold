//! Whole-file `write`, `delete`, `move`, and multi-file `changes` (#1736).
//!
//! One decision before the first write (`plan::plan` via the proved
//! `native::change::admit`), a synced journal line before the first write
//! of any multi-file change and closed after the last, and preimage
//! recheck at every write so a torn change stops and names what holds the
//! new text.
mod ops;
mod plan;

use super::create::{publish_beyond, publish_new};
use super::{Edit, digest, hex, many, publish};
use crate::journal::change::OpenChange;
use crate::tools::failed;
use ops::{FileOp, Planned, journal_cells};
use std::path::Path;
use writfold_harness::claim::{Claimed, Claims};
use writfold_harness::did::Did;
use writfold_harness::tool::{Call, Coverage, Outcome, Receipt, Status};
use writfold_harness::wants::Act;

/// Parse one file operation from a JSON object and its path.
fn parse_one(path: &str, obj: &serde_json::Value) -> Result<FileOp, String> {
    if path.is_empty() {
        return Err("edit: missing \"path\"".into());
    }
    let has = |k: &str| obj.get(k).is_some();
    let count = usize::from(has("before") || has("after"))
        + usize::from(has("edits"))
        + usize::from(has("create"))
        + usize::from(has("write"))
        + usize::from(has("delete"))
        + usize::from(has("move"));
    if count != 1 {
        return Err(
            "edit: give exactly one of `before`/`after`, `edits`, `create`, `write`, `delete`, or `move`"
                .into(),
        );
    }
    if let Some(text) = obj.get("create") {
        let text = text.as_str().ok_or("edit: `create` must be a string")?;
        return Ok(FileOp::Create {
            path: path.to_owned(),
            text: text.to_owned(),
        });
    }
    if let Some(text) = obj.get("write") {
        let text = text.as_str().ok_or("edit: `write` must be a string")?;
        return Ok(FileOp::Write {
            path: path.to_owned(),
            text: text.to_owned(),
        });
    }
    if let Some(del) = obj.get("delete") {
        if del.as_bool() != Some(true) {
            return Err("edit: `delete` must be true".into());
        }
        return Ok(FileOp::Delete {
            path: path.to_owned(),
        });
    }
    if let Some(dst) = obj.get("move") {
        let dst = dst
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("edit: `move` must be a non-empty destination path")?;
        return Ok(FileOp::Move {
            src: path.to_owned(),
            dst: dst.to_owned(),
        });
    }
    let edits = many::replacements(obj)?;
    Ok(FileOp::Splice {
        path: path.to_owned(),
        edits,
    })
}

/// Whether `args` uses any of the #1736 forms (`write`, `delete`, `move`,
/// or `changes`).
pub(super) fn is_change_form(args: &serde_json::Value) -> bool {
    ["write", "delete", "move", "changes"]
        .iter()
        .any(|key| args.get(key).is_some())
}

fn parse_ops(call: &Call, args: &serde_json::Value) -> Result<Vec<FileOp>, String> {
    if let Some(list) = args.get("changes") {
        let list = list
            .as_array()
            .ok_or("edit: `changes` must be a list of file changes")?;
        if list.is_empty() {
            return Err("error: `changes` is empty; list the changes".into());
        }
        let mut ops = Vec::with_capacity(list.len());
        for item in list {
            let path = item["path"]
                .as_str()
                .ok_or("edit: each entry of `changes` needs \"path\"")?;
            ops.push(parse_one(path, item)?);
        }
        return Ok(ops);
    }
    Ok(vec![parse_one(&call.subject, args)?])
}

/// Delete `file` only if its bytes still hash to `was`, then sync its parent.
fn remove_checked(claimed: &Claimed, file: &Path, was: &[u8]) -> Result<(), String> {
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

fn short_hex(bytes: &[u8]) -> String {
    hex(bytes)
}

fn op_label(op: &Planned) -> String {
    match op {
        Planned::Splice { path, .. }
        | Planned::Create { path, .. }
        | Planned::WriteNew { path, .. }
        | Planned::WriteOver { path, .. }
        | Planned::Delete { path, .. } => path.clone(),
        Planned::Move { dst_path, .. } => dst_path.clone(),
    }
}

fn format_row(op: &Planned) -> String {
    match op {
        Planned::Splice {
            path,
            was,
            new_digest,
            places,
            ..
        } => {
            let word = if *places == 1 { "place" } else { "places" };
            format!(
                "  {path}   sha256 {} -> {}   {places} {word}\n",
                short_hex(was),
                short_hex(new_digest)
            )
        }
        Planned::Create {
            path, new_digest, ..
        }
        | Planned::WriteNew {
            path, new_digest, ..
        } => format!(
            "  {path}   absent -> sha256 {}   created\n",
            short_hex(new_digest)
        ),
        Planned::WriteOver {
            path,
            was,
            new_digest,
            ..
        } => format!(
            "  {path}   sha256 {} -> {}   written whole\n",
            short_hex(was),
            short_hex(new_digest)
        ),
        Planned::Delete { path, was, .. } => {
            format!("  {path}   sha256 {} -> absent\n", short_hex(was))
        }
        Planned::Move {
            src_path,
            dst_path,
            digest,
            ..
        } => format!(
            "  {src_path} -> {dst_path}   sha256 {}   moved, bytes unchanged\n",
            short_hex(digest)
        ),
    }
}

impl Edit {
    fn execute_move(
        &self,
        call: &Call,
        claims: &Claims<'_>,
        src: &super::Target,
        (dst_place, dst_beyond): (&Path, &Option<std::path::PathBuf>),
        (bytes, src_digest, src_whole): (&[u8], &[u8], bool),
    ) -> Result<(), String> {
        // Target first, non-overwriting (`move_keeps_bytes`).
        let claimed_dst = claims.path(Act::Write, dst_place)?;
        match dst_beyond {
            Some(real) => publish_beyond(&claimed_dst, real, bytes)?,
            None => publish_new(&claimed_dst, dst_place, bytes)?,
        }
        let claimed_src = claims.path(Act::Write, &src.lands())?;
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
        Ok(())
    }

    /// Execute one planned operation with preimage recheck and view update.
    fn execute_one(&self, call: &Call, claims: &Claims<'_>, op: &Planned) -> Result<(), String> {
        match op {
            Planned::Splice {
                target,
                was,
                after,
                new_digest,
                ..
            } => {
                let claimed = claims.path(Act::Write, &target.lands())?;
                publish(&claimed, call.id.0, &target.io, after, was)?;
                self.seen
                    .wrote_splice(call.agent, &target.file, new_digest.clone());
            }
            Planned::Create {
                place,
                beyond,
                after,
                new_digest,
                ..
            }
            | Planned::WriteNew {
                place,
                beyond,
                after,
                new_digest,
                ..
            } => {
                let claimed = claims.path(Act::Write, place)?;
                match beyond {
                    Some(real) => publish_beyond(&claimed, real, after)?,
                    None => publish_new(&claimed, place, after)?,
                }
                if let Ok(canon) = std::fs::canonicalize(place) {
                    self.seen
                        .wrote_whole(call.agent, &canon, new_digest.clone());
                }
            }
            Planned::WriteOver {
                target,
                was,
                after,
                new_digest,
                ..
            } => {
                let claimed = claims.path(Act::Write, &target.lands())?;
                publish(&claimed, call.id.0, &target.io, after, was)?;
                self.seen
                    .wrote_whole(call.agent, &target.file, new_digest.clone());
            }
            Planned::Delete { target, was, .. } => {
                let claimed = claims.path(Act::Write, &target.lands())?;
                remove_checked(&claimed, &target.io, was)?;
                self.seen.deleted(call.agent, &target.file);
            }
            Planned::Move {
                src,
                dst_place,
                dst_beyond,
                bytes,
                digest: src_digest,
                src_whole,
                ..
            } => {
                self.execute_move(
                    call,
                    claims,
                    src,
                    (dst_place, dst_beyond),
                    (bytes, src_digest, *src_whole),
                )?;
            }
        }
        Ok(())
    }
}

fn torn_failure(done_names: &[String], planned: &[Planned], idx: usize, why: &str) -> Outcome {
    let failed_at = op_label(&planned[idx]);
    if done_names.is_empty() {
        return failed(format!("{failed_at}: not changed: {why}"));
    }
    let rest: Vec<String> = planned
        .get(idx..)
        .unwrap_or(&[])
        .iter()
        .map(op_label)
        .collect();
    failed(format!(
        "changed {} of {} files, then stopped: {failed_at} is not as you saw it ({why})\n  hold the new text: {}      not changed: {}\nnext: read {failed_at}, then ask for the rest",
        done_names.len(),
        planned.len(),
        done_names.join(", "),
        rest.join(", ")
    ))
}

impl Edit {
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
        let mut rows = String::new();
        for (idx, op) in planned.iter().enumerate() {
            if let Err(why) = self.execute_one(call, claims, op) {
                if multi {
                    #[expect(
                        clippy::let_underscore_must_use,
                        reason = "best-effort close of torn change journal line"
                    )]
                    let _ = self.seen.journal_change_closed(call.id);
                }
                return torn_failure(&done_names, &planned, idx, &why);
            }
            done_names.push(op_label(op));
            rows.push_str(&format_row(op));
        }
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
