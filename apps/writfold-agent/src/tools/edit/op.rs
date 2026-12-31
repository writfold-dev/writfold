//! Pure first-order operation description for `edit` (#1744).
//!
//! Translates a tool call's arguments into a single first-order
//! [`OpKind::Change`] request with zero filesystem, process, or network IO.
use super::many;
use writfold_core::native::splice::batch::Replace;
use writfold_core::native::turn::op::OpKind;
use writfold_harness::tool::Call;

/// Maximum files a single `edit` call may declare in one change operation.
pub(super) const MAX_CHANGE_CELLS: usize = 64;

/// Pure first-order payload produced by [`describe`] for the `edit` performer.
pub(super) enum EditOp {
    Replace(Vec<Replace>),
    Create(String),
    Change(serde_json::Value),
    Undo(u64),
}

/// First-order operation descriptor handed to `perform::dispatch` and judged
/// via `writfold_core::native::turn::op::judge_op` before any IO runs (#1744).
pub(super) struct Described {
    pub kind: OpKind,
    pub within_bound: bool,
    pub op: EditOp,
}

/// Pure function mapping `call` to one first-order `OpKind::Change` operation.
/// Performs no IO.
pub(super) fn describe(call: &Call) -> Result<Described, String> {
    let args: serde_json::Value = serde_json::from_str(&call.args).unwrap_or_default();
    if let Some(id) = args.get("undo") {
        let target = id
            .as_u64()
            .ok_or("edit: `undo` must be a positive call number")?;
        let others = [
            "before", "after", "edits", "create", "write", "delete", "move", "changes",
        ]
        .iter()
        .any(|k| args.get(k).is_some());
        if others {
            return Err("edit: `undo` cannot be combined with other edit arguments".into());
        }
        return Ok(Described {
            kind: OpKind::Change,
            within_bound: target > 0,
            op: EditOp::Undo(target),
        });
    }
    if super::change::is_change_form(&args) {
        let cell_count = args
            .get("changes")
            .and_then(serde_json::Value::as_array)
            .map_or(1, Vec::len);
        let within_bound = cell_count > 0 && cell_count <= MAX_CHANGE_CELLS;
        return Ok(Described {
            kind: OpKind::Change,
            within_bound,
            op: EditOp::Change(args),
        });
    }
    if let Some(text) = args.get("create") {
        let others = ["before", "after", "edits"]
            .iter()
            .any(|key| args.get(key).is_some());
        return match text.as_str() {
            Some(text) if !others => Ok(Described {
                kind: OpKind::Change,
                within_bound: true,
                op: EditOp::Create(text.to_owned()),
            }),
            _ => Err("a create is {\"create\": \"the new file's text\"} alone".into()),
        };
    }
    let list = many::replacements(&args)?;
    Ok(Described {
        kind: OpKind::Change,
        within_bound: !list.is_empty(),
        op: EditOp::Replace(list),
    })
}
