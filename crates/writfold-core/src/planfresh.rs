//! The plan's standing at a guard (#377, RFC 2026-12-05-plan-fresh):
//! `plan.fresh`, law U over the run's done steps of the newest round
//! (`Calculus.planFresh`, an instance of `Calculus.universal` with the
//! empty universe allowed).
//!
//! The caller folds the plan, judges its done steps as `plan status`
//! does and counts them: `stale`, the done steps that read `!stale` on a
//! told answer (a gate that met them no longer holds, a premise moved or
//! no longer resolves; `plan::premise::stale`), and `unread`, the other
//! done steps whose records did not all read. A stale step is a witness,
//! so a doubt never hides it; a step that did not read, or a plan that
//! was not read, never passes and never says unmet on its own. An earlier
//! loop round is history and is not counted. In the Charon `start_from`
//! list; `proofs/Writfold/PlanFresh.lean` proves it for every input.
use crate::guard::Fact;
use crate::guard::require::Looked;

/// `plan.fresh`: unknown unless the plan was read; then unmet when a done
/// step of the newest round is stale, unknown when a done step's records
/// did not all read, and met otherwise (a run with no plan, or nothing
/// done yet, is fresh).
pub fn plan_fact(read: Looked, stale: usize, unread: usize) -> Fact {
    match read {
        Looked::No | Looked::Failed => Fact::Unknown,
        Looked::Read => {
            if stale > 0 {
                Fact::Unmet
            } else if unread > 0 {
                Fact::Unknown
            } else {
                Fact::Met
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::plan_fact;
    use crate::guard::Fact;
    use crate::guard::require::Looked;

    #[test]
    fn a_stale_step_is_a_witness_and_a_doubt_never_passes() {
        for (stale, unread, want) in [
            (0, 0, Fact::Met),
            (0, 1, Fact::Unknown),
            (1, 0, Fact::Unmet),
            (1, 1, Fact::Unmet),
            (usize::MAX, usize::MAX, Fact::Unmet),
        ] {
            assert_eq!(plan_fact(Looked::Read, stale, unread), want);
            assert_eq!(plan_fact(Looked::No, stale, unread), Fact::Unknown);
            assert_eq!(plan_fact(Looked::Failed, stale, unread), Fact::Unknown);
        }
    }
}
