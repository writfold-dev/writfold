//! Pre-performer admission gate for `edit` via `turn::op::judge_op` (#1744).
//!
//! Translates the call via the pure [`super::op::describe`] function, judges
//! the resulting [`OpRequest`] through the proved
//! `writfold_core::native::turn::op::judge_op`, and invokes IO ONLY when the
//! kernel returns `OpStep::Perform(OpKind::Change)`.
use super::Edit;
use super::op::{EditOp, describe};
use crate::tools::failed;
use writfold_core::native::turn::op::{OpKind, OpRequest, OpStep, judge_op};
use writfold_harness::claim::Claims;
use writfold_harness::tool::{Call, Coverage, Outcome, Receipt, Status};
use writfold_harness::wants::Act;

/// Gate an `edit` call through `judge_op` before invoking the IO performer.
pub(crate) fn dispatch(
    edit: &Edit,
    call: &Call,
    claims: &Claims<'_>,
    stamp_fresh: bool,
) -> Outcome {
    let described = match describe(call) {
        Ok(described) => described,
        Err(why) => return failed(why),
    };
    let in_scope = claims.is_unchecked() || claims.does(Act::Write);
    let verdict_passed = claims.is_unchecked() || !claims.held.is_empty();
    let req = OpRequest {
        kind: described.kind,
        in_scope,
        within_bound: described.within_bound,
        verdict_passed,
        stamp_fresh,
    };
    match judge_op(req) {
        OpStep::Perform(OpKind::Change) => execute(edit, call, claims, described.op),
        OpStep::FaultOutOfBound => failed(
            "fault: edit requested an operation outside its declared bound; nothing was performed"
                .into(),
        ),
        OpStep::Refuse => failed(
            "refused: edit operation is outside held scope or verdict did not pass; nothing was performed"
                .into(),
        ),
        OpStep::Rejudge => failed(
            "rejudge: verdict stamp moved before edit performer started; nothing was performed"
                .into(),
        ),
        OpStep::Perform(_) => {
            failed("fault: edit performer only executes Change operations".into())
        }
    }
}

/// Performer body: executes ONLY the admitted IO operation, deciding no policy.
fn execute(edit: &Edit, call: &Call, claims: &Claims<'_>, op: EditOp) -> Outcome {
    match op {
        EditOp::Change(args) => edit.apply_change(call, claims, &args),
        EditOp::Create(text) => edit.create(call, claims, &text),
        EditOp::Replace(list) => edit.replace(call, claims, &list),
        EditOp::Undo(target) => {
            let claimed = match claims.act(writfold_harness::wants::Want::tree(Act::Write)) {
                Ok(claimed) => claimed,
                Err(why) => return failed(why),
            };
            match edit
                .undo
                .undo(&claimed, Some(target), Some(call.agent), &edit.seen)
            {
                Ok(text) => Outcome {
                    pictures: Vec::new(),
                    did: Vec::new(),
                    status: Status::Ok,
                    text,
                    receipt: Receipt {
                        record: None,
                        source: None,
                        coverage: Coverage::Whole,
                        lines: None,
                    },
                },
                Err(why) => failed(why),
            }
        }
    }
}
