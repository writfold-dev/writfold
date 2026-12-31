//! Pure decision kernels for followed flows step 4 (#1886):
//!
//! - Host step gate timing (`host_gate_runs`): gates run when a step ends
//!   or before a guarded act, never after each edit.
//! - Flow-in-flow cycle refusal (`flow_cycle`): unfolding `needs flow NAME`
//!   refuses any flow already on the active unfolding stack.
//! - Deadlock & subject-undo lint (`edge_ok`, `check_stratified`): every step
//!   owes only earlier steps (`to < from`) and no later step writes a subject
//!   read by an earlier step.
//! - Next allowed step (`first_unmet_dep`, `next_allowed_step`): walks down
//!   unmet `Owes` dependencies until reaching an unmet step whose own owed
//!   dependencies all hold, guaranteeing the step named by a refusal is
//!   itself allowed.

use super::{StepEvent, step_holds};

/// When the host considers running a step's gates (#1886).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GateTrigger {
    /// A step ended.
    StepEnd,
    /// Before a guarded act (commit, push, guarded write).
    BeforeAct,
    /// Immediately after an ordinary file edit.
    AfterEdit,
}

/// Kind of dependency or invalidation edge between two unfolded steps (#1886).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EdgeKind {
    /// Step `from` owes step `to` (must satisfy `to < from`).
    Owes,
    /// Step `from` writes a subject read by step `to` (forbidden when `to < from`).
    Undoes,
}

/// One directed relationship between two step indices in an unfolded flow (#1886).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StepEdge {
    pub from: u32,
    pub to: u32,
    pub kind: EdgeKind,
}

/// Verdict of the flow deadlock and subject-undo lint (#1886).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeadlockVerdict {
    /// Stratified: every step owes only earlier steps and no later step undoes an earlier subject.
    Stratified,
    /// Some step owes itself or a later step (potential deadlock / cycle).
    OwesNotEarlier,
    /// Some later step writes a subject read by an earlier step (subject undo / livelock).
    UndoesEarlier,
}

/// Whether the host runs step gates at `trigger` (#1886):
/// gates run when a step ends or before a guarded act, never after each edit.
pub fn host_gate_runs(trigger: GateTrigger) -> bool {
    match trigger {
        GateTrigger::StepEnd | GateTrigger::BeforeAct => true,
        GateTrigger::AfterEdit => false,
    }
}

/// Whether `flow_id` is already on the active unfolding stack (a flow cycle, #1886).
pub fn flow_cycle(flow_id: u32, active_stack: &[u32]) -> bool {
    let mut i = 0;
    while i < active_stack.len() {
        if active_stack[i] == flow_id {
            return true;
        }
        i += 1;
    }
    false
}

/// Check whether one edge obeys stratification (#1886):
/// `Owes` requires `to < from`; `Undoes` forbids `to < from`.
pub fn edge_ok(edge: StepEdge) -> DeadlockVerdict {
    match edge.kind {
        EdgeKind::Owes => {
            if edge.to < edge.from {
                DeadlockVerdict::Stratified
            } else {
                DeadlockVerdict::OwesNotEarlier
            }
        }
        EdgeKind::Undoes => {
            if edge.to < edge.from {
                DeadlockVerdict::UndoesEarlier
            } else {
                DeadlockVerdict::Stratified
            }
        }
    }
}

/// Check every edge of an unfolded flow for deadlock or subject undo (#1886).
pub fn check_stratified(edges: &[StepEdge]) -> DeadlockVerdict {
    let mut i = 0;
    while i < edges.len() {
        let v = edge_ok(edges[i]);
        if !matches!(v, DeadlockVerdict::Stratified) {
            return v;
        }
        i += 1;
    }
    DeadlockVerdict::Stratified
}

/// First unmet `Owes` dependency of `step` in `edges` under `trace` (#1886).
pub fn first_unmet_dep(step: u32, edges: &[StepEdge], trace: &[StepEvent]) -> Option<u32> {
    let mut i = 0;
    while i < edges.len() {
        let e = edges[i];
        if matches!(e.kind, EdgeKind::Owes) && e.from == step && !step_holds(e.to, trace) {
            return Some(e.to);
        }
        i += 1;
    }
    None
}

/// Walk down unmet `Owes` dependencies from `target` (bounded by `fuel`)
/// until reaching an unmet step whose own owed dependencies all hold,
/// guaranteeing the next step a refusal names is itself allowed (#1886).
pub fn next_allowed_step(
    target: u32,
    edges: &[StepEdge],
    trace: &[StepEvent],
    fuel: u32,
) -> Option<u32> {
    let mut cur = match first_unmet_dep(target, edges, trace) {
        Some(t) => t,
        None => return None,
    };
    let mut remaining = fuel;
    while remaining > 0 {
        match first_unmet_dep(cur, edges, trace) {
            None => return Some(cur),
            Some(deeper) => {
                cur = deeper;
                remaining -= 1;
            }
        }
    }
    match first_unmet_dep(cur, edges, trace) {
        None => Some(cur),
        Some(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_gates_and_flow_cycles() {
        assert!(host_gate_runs(GateTrigger::StepEnd));
        assert!(host_gate_runs(GateTrigger::BeforeAct));
        assert!(!host_gate_runs(GateTrigger::AfterEdit));

        assert!(!flow_cycle(2, &[0, 1]));
        assert!(flow_cycle(1, &[0, 1]));
        assert!(flow_cycle(0, &[0]));
    }

    #[test]
    fn stratification_and_next_allowed_step() {
        let good = [
            StepEdge {
                from: 1,
                to: 0,
                kind: EdgeKind::Owes,
            },
            StepEdge {
                from: 2,
                to: 1,
                kind: EdgeKind::Owes,
            },
            StepEdge {
                from: 0,
                to: 2,
                kind: EdgeKind::Undoes,
            },
        ];
        assert_eq!(check_stratified(&good), DeadlockVerdict::Stratified);

        let cyc = [StepEdge {
            from: 1,
            to: 2,
            kind: EdgeKind::Owes,
        }];
        assert_eq!(check_stratified(&cyc), DeadlockVerdict::OwesNotEarlier);

        let undo = [StepEdge {
            from: 2,
            to: 1,
            kind: EdgeKind::Undoes,
        }];
        assert_eq!(check_stratified(&undo), DeadlockVerdict::UndoesEarlier);

        // With empty trace, target 2 owes 1 which owes 0 -> next_allowed_step names 0.
        assert_eq!(next_allowed_step(2, &good, &[], 4), Some(0));
        // After step 0 is done, target 2 -> next_allowed_step names 1.
        assert_eq!(
            next_allowed_step(2, &good, &[StepEvent::Did(0)], 4),
            Some(1)
        );
        // After steps 0 and 1 are done, target 2 has no unmet deps -> None.
        assert_eq!(
            next_allowed_step(2, &good, &[StepEvent::Did(1), StepEvent::Did(0)], 4),
            None
        );
        // Moving step 1 re-opens step 1; moving both 0 and 1 re-opens step 0 first.
        assert_eq!(
            next_allowed_step(
                2,
                &good,
                &[StepEvent::Moved(1), StepEvent::Did(1), StepEvent::Did(0)],
                4,
            ),
            Some(1)
        );
        assert_eq!(
            next_allowed_step(
                2,
                &good,
                &[
                    StepEvent::Moved(0),
                    StepEvent::Moved(1),
                    StepEvent::Did(1),
                    StepEvent::Did(0),
                ],
                4,
            ),
            Some(0)
        );
    }
}
