//! The re-check under the KB write lock. Every plan write decides from a
//! fold read before the lock is taken; another session in the same clone
//! may write in between. So each plan write carries an [`Op::Check`] guard
//! that the write protocol checks under the lock with every other guard
//! ([`crate::write::atomic`]), before any byte is published: the run's
//! events are folded again and the decision must still stand, else the
//! write is refused (exit 3) and nothing is written.
//!
//! - `deliver withdraw`: the revision tip is unchanged and no done step
//!   binds the candidate;
//! - `plan set` (and `plan use` on a run without a plan): no splice exists;
//! - `plan advance` and `plan skip`: the step is still the current one;
//! - `plan repin`: the current step is still the current one, or there
//!   was none and there is none, so the steps done are the ones the pin
//!   was built from;
//! - `plan repin --premise`: the adoption's ordinal is still the next one
//!   for that premise of that step;
//! - `plan use`: the step it splices under is still current and nothing
//!   was spliced under it since, so the ordinal decided is still the next
//!   one (re-checking only the current step lets two splices decided at
//!   one ordinal both land, out of order).
//!
//! Ordinary mutations also pin the revision tip (including genesis) and,
//! for changes to the plan or its policy, the whole parent when available.
//! Across clones the epoch in each event enables replay to detect an old
//! write that would have changed a revision's basis.
use super::{Loaded, fold};
use crate::error::{KbError, Result};
use crate::write::{Check, Op};
use std::path::Path;

/// What a plan write decided from its fold.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Decided {
    /// Re-evaluate the whole proposal, including its exact parent.
    Revise(super::revision::Proposal),
    /// The run had no plan.
    Unplanned,
    /// This step (its path) was the current one.
    Current(String),
    /// No step was current: every step was closed (`plan repin`).
    NoCurrent,
    /// A splice under `parent` at `ordinal`; `current`: `parent` was the
    /// current step (false for a required end template at the root).
    Splice {
        parent: String,
        ordinal: u64,
        current: bool,
    },
    /// The `ordinal`-th adoption of `premise` on step `node` (#327): the
    /// ordinal is still the next one for that premise of that step.
    Adoption {
        node: String,
        premise: String,
        ordinal: u64,
    },
}

/// The basis to check in one locked read. Evidence tied to an epoch
/// need not pin every close and policy change in that epoch.
#[derive(Clone, Debug)]
pub enum Guard {
    Decision(Decided),
    Epoch(Option<String>),
    Unbound {
        tip: Option<String>,
        candidate: String,
    },
    Mutation {
        tip: Option<String>,
        parent: Option<String>,
        decided: Decided,
    },
}

fn op(run_dir: &str, run: &str, guard: Guard) -> Op {
    let (run_dir, run) = (run_dir.to_owned(), run.to_owned());
    Op::Check(Check::new(move |root| check(root, &run_dir, &run, &guard)))
}

/// The guard op for a decision about the run filed under `run_dir`.
pub fn guard(run_dir: &str, run: &str, decided: Decided) -> Op {
    op(run_dir, run, Guard::Decision(decided))
}

/// Refuse publication against an unresolved or different revision.
pub fn epoch_guard(run_dir: &str, run: &str, tip: Option<&str>) -> Op {
    op(run_dir, run, Guard::Epoch(tip.map(str::to_owned)))
}

/// A done event can bind the candidate without changing the revision tip.
pub(crate) fn unbound_guard(
    run_dir: &str,
    run: &str,
    graph: &fold::Graph,
    candidate: &str,
) -> Result<Op> {
    graph.resolved()?;
    super::delivery_mark::unbound(graph, run_dir, candidate)?;
    let guard = Guard::Unbound {
        tip: graph.tip.clone(),
        candidate: candidate.to_owned(),
    };
    Ok(op(run_dir, run, guard))
}

pub(super) fn mutation(loaded: &Loaded, decided: Decided) -> Op {
    let guard = Guard::Mutation {
        tip: loaded.graph.tip.clone(),
        parent: loaded.graph.parent.clone(),
        decided,
    };
    op(&crate::runs::dir(&loaded.rec), &loaded.rec.id, guard)
}

/// Why `decided` no longer stands on `graph`, if it does not
/// ([`writfold_core::plan::recheck::still_stands`]).
pub fn changed(graph: &fold::Graph, decided: &Decided) -> Option<String> {
    use writfold_core::plan::recheck::{self, Moved};
    let current = graph
        .current()
        .and_then(|i| graph.steps.get(i))
        .map(|s| s.path.as_str());
    let (kernel, named, next) = match decided {
        Decided::Unplanned => (recheck::Decided::Unplanned, None, 0),
        // These decisions require additional reads under the lock.
        Decided::Adoption { .. } | Decided::Revise(_) => return None,
        Decided::Current(path) => (recheck::Decided::Current, Some(path.as_str()), 0),
        Decided::NoCurrent => (recheck::Decided::Current, None, 0),
        Decided::Splice {
            parent,
            ordinal,
            current,
        } => (
            recheck::Decided::Splice {
                parent_current: *current,
                ordinal: *ordinal,
            },
            Some(parent.as_str()),
            graph.next_ordinal(parent),
        ),
    };
    // What the decision named as current (a step, or none) is so still.
    let is_current = match decided {
        Decided::NoCurrent => current.is_none(),
        _ => named.is_some_and(|path| current == Some(path)),
    };
    match recheck::still_stands(&kernel, graph.planned(), is_current, next)? {
        Moved::Planned => Some("a plan was set meanwhile".into()),
        Moved::NotCurrent => Some(match named {
            Some(path) => format!(
                "{path} is no longer the current step (now {})",
                current.unwrap_or("no step")
            ),
            None => format!(
                "a step is open again (now {})",
                current.unwrap_or("no step")
            ),
        }),
        Moved::Taken => {
            let under = match named.unwrap_or_default() {
                "" => "the root",
                p => p,
            };
            let ordinal = match decided {
                Decided::Splice { ordinal, .. } => *ordinal,
                _ => next,
            };
            Some(format!(
                "another splice under {under} took ordinal {ordinal}"
            ))
        }
    }
}

fn refused(why: &str) -> KbError {
    KbError::Refused(format!(
        "the plan changed since this command read it ({why}); nothing written; rerun"
    ))
}

fn held(expected: &str, actual: Option<&str>) -> bool {
    use writfold_core::pin::{Pin, revision};
    revision(expected.as_bytes(), actual.map(str::as_bytes)) == Pin::Held
}

fn epoch(graph: &fold::Graph, expected: Option<&str>) -> Result<()> {
    let same = match expected {
        None => graph.tip.is_none(),
        Some(tip) => held(tip, graph.tip.as_deref()),
    };
    if !same {
        return Err(refused("the plan revision changed"));
    }
    Ok(())
}

/// Check the guard under the lock before publishing any operation.
fn check(root: &Path, run_dir: &str, run: &str, guard: &Guard) -> Result<()> {
    let graph = fold::read(root, run_dir, run);
    locked(root, run_dir, run, &graph, guard)
}

fn locked(root: &Path, run_dir: &str, run: &str, graph: &fold::Graph, guard: &Guard) -> Result<()> {
    graph.resolved()?;
    let (decided, parent) = match guard {
        Guard::Epoch(tip) => return epoch(graph, tip.as_deref()),
        Guard::Unbound { tip, candidate } => {
            epoch(graph, tip.as_deref())?;
            return super::delivery_mark::unbound(graph, run_dir, candidate);
        }
        Guard::Decision(decided) => (decided, None),
        Guard::Mutation {
            tip,
            parent,
            decided,
        } => {
            epoch(graph, tip.as_deref())?;
            (decided, parent.as_deref())
        }
    };
    match decided {
        Decided::Revise(proposal) => super::revise::recheck(root, run_dir, run, graph, proposal),
        // An adoption is a statement beside a completion, not a policy change.
        Decided::Adoption {
            node,
            premise,
            ordinal,
        } => super::adopt::recheck(root, run_dir, run, (node, premise, *ordinal)),
        _ => {
            // Keep the more specific current-step and ordinal diagnostics.
            if let Some(why) = changed(graph, decided) {
                return Err(refused(&why));
            }
            if parent.is_some_and(|p| !held(p, graph.parent.as_deref())) {
                return Err(refused("the recorded events or policy changed"));
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Decided, Guard, Path, fold::Graph, locked};
    use crate::plan::{event, fold, template};

    fn passes(graph: &Graph, guard: &Guard) -> bool {
        locked(Path::new("."), "runs/r", "r", graph, guard).is_ok()
    }

    #[test]
    fn an_unchanged_current_step_does_not_pin_the_parent_or_epoch() -> Result<(), String> {
        let snapshot = b"schema = \"writfold-plan/1\"\nname = \"change\"\nsteps = [\"test:\"]\n";
        let splice = event::Event::Splice(event::Splice {
            parent: String::new(),
            template: "change".into(),
            digest: template::digest(snapshot),
            ordinal: 1,
            again: false,
            source: ".writfold/plans/change.toml".into(),
            includes: Vec::new(),
            until: Vec::new(),
            saw: Vec::new(),
            records: event::Baseline::default(),
            recorded: "2026-11-12T00:00:00Z".into(),
        });
        let text = String::from_utf8(event::bytes("r", &splice)).map_err(|e| e.to_string())?;
        let files = vec![(event::name(&splice), text)];
        let mut graph = fold::fold("r", "runs/r/plan", files, &|_| Some(snapshot.to_vec()));
        graph.parent = Some("initial".into());
        let decision = Guard::Mutation {
            tip: None,
            parent: graph.parent.clone(),
            decided: Decided::Current("change#1/test".into()),
        };
        assert!(passes(&graph, &decision));
        graph.parent = Some("repinned".into());
        assert!(!passes(&graph, &decision));
        // An evidence writer pins only the epoch, not every policy change.
        assert!(passes(&graph, &Guard::Epoch(None)));
        graph.parent = None;
        assert!(!passes(&graph, &decision));
        graph.parent = Some("initial".into());
        graph.tip = Some("new".into());
        assert!(!passes(&graph, &decision));
        Ok(())
    }

    #[test]
    fn a_lost_or_changed_epoch_refuses_even_adoption_and_evidence() {
        for before in [None, Some("old")] {
            let tip = before.map(str::to_owned);
            let adoption = Guard::Mutation {
                tip: tip.clone(),
                parent: None,
                decided: Decided::Adoption {
                    node: "change#1/test".into(),
                    premise: "task".into(),
                    ordinal: 1,
                },
            };
            let evidence = Guard::Epoch(tip.clone());
            let mut graph = Graph {
                tip,
                ..Graph::default()
            };
            assert!(passes(&graph, &evidence));
            graph.obstruction = Some("fork".into());
            assert!(!passes(&graph, &adoption));
            assert!(!passes(&graph, &evidence));
            graph.obstruction = None;
            for after in [None, Some("new")] {
                if before != after {
                    graph.tip = after.map(str::to_owned);
                    assert!(!passes(&graph, &adoption));
                    assert!(!passes(&graph, &evidence));
                }
            }
        }
    }
}
