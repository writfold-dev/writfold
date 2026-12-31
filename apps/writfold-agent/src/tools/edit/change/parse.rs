//! Argument parsing and result formatting for multi-file `edit` changes (#1736).
use super::super::{hex, many};
use super::ops::{FileOp, Planned};
use crate::tools::failed;
use writfold_harness::tool::{Call, Outcome};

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

pub(super) fn parse_ops(call: &Call, args: &serde_json::Value) -> Result<Vec<FileOp>, String> {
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

pub(super) fn op_label(op: &Planned) -> String {
    match op {
        Planned::Splice { path, .. }
        | Planned::Create { path, .. }
        | Planned::WriteNew { path, .. }
        | Planned::WriteOver { path, .. }
        | Planned::Delete { path, .. } => path.clone(),
        Planned::Move { dst_path, .. } => dst_path.clone(),
    }
}

pub(super) fn format_row(op: &Planned) -> String {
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
                hex(was),
                hex(new_digest)
            )
        }
        Planned::Create {
            path, new_digest, ..
        }
        | Planned::WriteNew {
            path, new_digest, ..
        } => format!(
            "  {path}   absent -> sha256 {}   created\n",
            hex(new_digest)
        ),
        Planned::WriteOver {
            path,
            was,
            new_digest,
            ..
        } => format!(
            "  {path}   sha256 {} -> {}   written whole\n",
            hex(was),
            hex(new_digest)
        ),
        Planned::Delete { path, was, .. } => {
            format!("  {path}   sha256 {} -> absent\n", hex(was))
        }
        Planned::Move {
            src_path,
            dst_path,
            digest,
            ..
        } => format!(
            "  {src_path} -> {dst_path}   sha256 {}   moved, bytes unchanged\n",
            hex(digest)
        ),
    }
}

pub(super) fn torn_failure(
    done_names: &[String],
    planned: &[Planned],
    idx: usize,
    why: &str,
) -> Outcome {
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
