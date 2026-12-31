//! Unit tests for `native::turn::op` (#1744).
use super::*;

#[test]
fn judge_op_enforces_bound_scope_verdict_and_stamp() {
    for kind in [OpKind::Look, OpKind::Change, OpKind::Start, OpKind::Tell] {
        assert_eq!(
            judge_op(OpRequest {
                kind,
                in_scope: true,
                within_bound: true,
                verdict_passed: true,
                stamp_fresh: true,
            }),
            OpStep::Perform(kind)
        );
        assert_eq!(
            judge_op(OpRequest {
                kind,
                in_scope: true,
                within_bound: false,
                verdict_passed: true,
                stamp_fresh: true,
            }),
            OpStep::FaultOutOfBound
        );
        assert_eq!(
            judge_op(OpRequest {
                kind,
                in_scope: false,
                within_bound: true,
                verdict_passed: true,
                stamp_fresh: true,
            }),
            OpStep::Refuse
        );
        assert_eq!(
            judge_op(OpRequest {
                kind,
                in_scope: true,
                within_bound: true,
                verdict_passed: false,
                stamp_fresh: true,
            }),
            OpStep::Refuse
        );
        assert_eq!(
            judge_op(OpRequest {
                kind,
                in_scope: true,
                within_bound: true,
                verdict_passed: true,
                stamp_fresh: false,
            }),
            OpStep::Rejudge
        );
    }
}
