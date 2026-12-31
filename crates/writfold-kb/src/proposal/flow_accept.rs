//! `proposals accept` for a flow change proposal (#1888,
//! `FlowCalculus.proposal_changes_no_flow`):
//!
//! Only an operator (`Author::Operator`, witnessed via `Answer` or `Typed`)
//! may accept a flow proposal. Re-validates the proposed `writfold-flow/1`
//! content and checks `base_digest` against the active flow on disk before
//! writing `.writfold/flows/<id>.toml` atomically.
use super::flow::{self, FLOW_DIR};
use super::records::Settlement;
use super::{Pending, Stores};
use crate::author::Stamp;
use crate::emit::Answers as _;
use crate::emit::{Answer, Frame, Output};
use crate::error::{KbError, Result};
use crate::place::Place;
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use crate::write::{Op, atomic, is_slug};
use serde_json::Value;
use writfold_core::author::Author;

fn arg(pending: &Pending, key: &str) -> Result<String> {
    pending
        .proposal
        .args
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| KbError::Usage(format!("the flow proposal has no {key}")))
}

fn planned_op(ws: &Workspace, found: &Pending) -> Result<(String, Op)> {
    let id = &found.proposal.id;
    let flow_id = arg(found, "flow")?;
    let rel_path = arg(found, "path")?;
    let content = arg(found, "content")?;
    let base_digest = arg(found, "base_digest")?;
    let expected_path = format!("{FLOW_DIR}/{flow_id}.toml");
    if !is_slug(&flow_id) || rel_path != expected_path {
        return Err(KbError::Refused(format!(
            "proposal {id}: flow target {rel_path:?} does not match {expected_path:?}"
        )));
    }
    flow::validate_flow_toml(&flow_id, &content, &rel_path)?;
    let active_file = ws.root.join(&rel_path);
    let op = if base_digest == "absent" {
        if active_file.exists() {
            return Err(KbError::Refused(format!(
                "proposal {id}: active flow {rel_path} already exists; nothing was written, the proposal is kept"
            )));
        }
        Op::Create {
            path: rel_path.clone(),
            bytes: content.into_bytes(),
        }
    } else {
        if !active_file.is_file() {
            return Err(KbError::Refused(format!(
                "proposal {id}: active flow {rel_path} is missing (expected {base_digest}); nothing was written, the proposal is kept"
            )));
        }
        let current = atomic::digest(&crate::files::bytes(&active_file)?);
        if current != base_digest {
            return Err(KbError::Refused(format!(
                "proposal {id}: active flow {rel_path} changed since this proposal was filed (now {current}, expected {base_digest}); nothing was written, the proposal is kept"
            )));
        }
        Op::Replace {
            path: rel_path.clone(),
            expected: base_digest,
            bytes: content.into_bytes(),
        }
    };
    Ok((rel_path, op))
}

/// Accept a queued flow proposal as an operator, atomically updating
/// `.writfold/flows/<id>.toml` and settling the proposal.
pub(super) fn accept(
    ws: &Workspace,
    tool: &GitTool,
    request: &Place,
    probe: crate::write::Probe,
    stores: &Stores,
    found: &Pending,
    now: i64,
) -> Result<Output> {
    let stamp = Stamp::for_workspace(ws);
    if stamp.author() != Author::Operator {
        return Err(KbError::Refused(
            "only an operator may accept a flow proposal; a model session cannot change an active flow"
                .into(),
        ));
    }
    let id = &found.proposal.id;
    let (rel_path, op) = planned_op(ws, found)?;
    crate::write::apply(ws, &stores.state, "proposals accept", &[op], probe)?;
    let settlement = Settlement {
        id: id.to_owned(),
        outcome: "accepted".into(),
        record_path: Some(rel_path.clone()),
        author: stamp.clone(),
        session: ws.seat.session.clone(),
        created: crate::time::stamp(now),
    };
    let settled_rel = stores.settle(found, &settlement, probe)?;
    super::verb::commit_rel(ws, "proposals-accept", settled_rel.as_slice())?;

    let session = Session::open(ws, Some(tool), false, now)?;
    let mut answer = Answer::default();
    answer.rows.push(flow::row(found));
    let note = if let Some(rel) = settled_rel {
        format!(
            "flow proposal {id} accepted by {}: updated {rel_path} (settled in {rel}; nothing removed)",
            stamp.format_line()
        )
    } else {
        format!("flow proposal {id} accepted: updated {rel_path} and removed from local queue")
    };
    answer.notes.push(note);
    let frame = Frame {
        verb: "proposals-accept".into(),
        args: vec![id.clone()],
        budget: request.budget,
        cursor: request.cursor.clone(),
        json: request.json,
    };
    session.emit(&answer, &frame)
}
