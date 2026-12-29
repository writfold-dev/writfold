//! `/goal` and its box (#1600), as the loop sends them on: only the prompt
//! line's own command and the operator's Enter on the box open a goal.
use super::super::{Live, Present, Scene, tell};
use crate::{
    goal::How,
    live::{GoalOp, Msg},
    present::goal::Asked,
};
use writfold_harness::id::AgentId;
use writfold_harness_view::clock::Cause;

/// What followed `/goal`.
pub(super) fn typed(rest: &str, present: &mut Present, (scene, live): (&mut Scene, &Live)) {
    let busy = scene.working(AgentId::MAIN);
    let op = match present.goal_typed(rest, scene, busy) {
        Some(Asked::Done) => Some(GoalOp::End(How::Said)),
        Some(Asked::Drop) => Some(GoalOp::End(How::Dropped)),
        Some(Asked::More(n)) => Some(GoalOp::More(n)),
        Some(Asked::Shown) | None => None,
    };
    if let Some(op) = op {
        tell(live, Msg::Goal(op));
    }
    present.clock.mark(Cause::Input);
}

/// The box was answered.
pub(super) fn answered(approved: bool, present: &mut Present, live: &Live) {
    if let Some(stated) = present.close_goal_box(approved) {
        tell(live, Msg::Goal(GoalOp::Set(stated)));
    }
    present.clock.mark(Cause::Input);
}
