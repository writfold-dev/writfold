//! Premise pins (#257, `docs/rfcs/2026-12-02-premise-pins.md`): a plan step
//! may declare the KB records it relies on, and `plan advance` records the
//! revision of each with the done event. A premise is one more pin: each is
//! judged by [`crate::pin::revision`], and a done step reads `!stale` while
//! a gate no longer holds or a premise does not hold
//! ([`crate::pin::current_under`]). The step stays done and the current
//! step does not move back: nothing here touches the folded list.
//!
//! In the Charon `start_from` list (the whole `plan` module);
//! `proofs/Writfold/Premise.lean` proves [`stale`] for every input, and
//! that with no premises it is [`super::round::stale`] exactly.

use super::Node;
use super::round::all_met;
use crate::pin::{Pin, current_under};

/// [`super::round::stale`] with the step's premises: a done step of the
/// newest round is stale when a gate no longer holds, or a premise moved
/// or does not resolve. A superseded round is history: never stale. With
/// no premises this is exactly [`super::round::stale`].
pub fn stale(node: &Node, met: &[bool], superseded: bool, premises: &[Pin]) -> bool {
    if superseded {
        return false;
    }
    node.done && !current_under(all_met(met), premises)
}

#[cfg(test)]
mod tests {
    use super::stale;
    use crate::pin::Pin;
    use crate::plan::Node;
    use crate::plan::round::stale as round_stale;
    use alloc::vec::Vec;

    const PINS: [Pin; 4] = [Pin::Held, Pin::Moved, Pin::Aged, Pin::Unreadable];

    fn pin_lists() -> Vec<Vec<Pin>> {
        let mut out: Vec<Vec<Pin>> = Vec::new();
        out.push(Vec::new());
        for a in PINS {
            out.push([a].to_vec());
            for b in PINS {
                out.push([a, b].to_vec());
            }
        }
        out
    }

    fn met_lists() -> Vec<Vec<bool>> {
        let mut out: Vec<Vec<bool>> = Vec::new();
        out.push(Vec::new());
        for a in [false, true] {
            out.push([a].to_vec());
            for b in [false, true] {
                out.push([a, b].to_vec());
            }
        }
        out
    }

    #[test]
    fn a_done_step_is_stale_when_a_gate_or_a_premise_no_longer_holds() {
        for done in [false, true] {
            for skipped in [false, true] {
                for superseded in [false, true] {
                    for met in met_lists() {
                        for pins in pin_lists() {
                            let node = Node { done, skipped };
                            let owed = met.iter().any(|m| !*m);
                            let unheld = pins.iter().any(|p| *p != Pin::Held);
                            let want = !superseded && done && (owed || unheld);
                            assert_eq!(stale(&node, &met, superseded, &pins), want);
                            if pins.is_empty() {
                                assert_eq!(
                                    stale(&node, &met, superseded, &pins),
                                    round_stale(&node, &met, superseded)
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
