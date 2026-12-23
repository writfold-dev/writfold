//! One requirement's fact from what [`super::gather`] found: the dispatch
//! from a requirement to the kernel that decides it.
use super::{Facts, Owed, START, checkpoint, delivery, gates, prepared, published, saw};
use crate::guard::rules::{By, Require, Since};
use writfold_core::guard::Fact;
use writfold_core::guard::require::{Looked, gate_fact, run_current, settled_fact, step_fact};
use writfold_core::planfresh::plan_fact;

pub(super) fn fact(facts: &Facts, saw_keys: (Since, By), require: &Require) -> Owed {
    match require {
        Require::Saw(kind, pattern, whole) => {
            saw::fact(facts.saw.as_ref(), (*kind, *whole), pattern, saw_keys)
        }
        Require::CheckpointFresh => checkpoint::owed(facts.saw.as_ref()),
        Require::ClosedWhenDone => facts
            .closed
            .clone()
            .unwrap_or_else(|| Owed::of(Fact::Unknown, "the run was not judged".into())),
        Require::SitesWhole => facts
            .whole
            .clone()
            .unwrap_or_else(|| Owed::of(Fact::Unknown, "the session's marks were not read".into())),
        Require::RunCurrent => {
            let text = match &facts.run {
                Err(why) => why.clone(),
                Ok(rec) => format!("run {} is {}; {START}", rec.id, facts.state),
            };
            Owed::of(run_current(facts.run.is_ok(), facts.state == "open"), text)
        }
        Require::StepMet => facts
            .step
            .as_ref()
            .map(|(met, _)| met.clone())
            .unwrap_or_else(|| {
                let fact = step_fact(Looked::Failed, true, true, 0);
                Owed::of(fact, "the step was not judged".into())
            }),
        Require::StepSettled => facts
            .step
            .as_ref()
            .map(|(_, settled)| settled.clone())
            .unwrap_or_else(|| {
                let fact = settled_fact(Looked::Failed, true, true, 0, false);
                Owed::of(fact, "the step was not judged".into())
            }),
        Require::PlanFresh => facts.fresh.clone().unwrap_or_else(|| {
            let fact = plan_fact(Looked::Failed, 0, 0);
            Owed::of(fact, "the plan was not judged".into())
        }),
        Require::Published => published::owed(facts.published.as_ref()),
        Require::DeliveryReady(mode) => delivery::owed(facts.delivery.as_ref(), mode.as_deref()),
        Require::Prepared(p) => prepared::owed(facts.prepared.as_ref(), p),
        Require::Never => Owed::of(
            Fact::Unmet,
            "this rule always takes its action (require = [\"never\"])".into(),
        ),
        Require::TasksEnded => tasks_ended(&facts.running),
        Require::GatesMet => gates::met(facts),
        Require::Gate(id) => match &facts.gates {
            None => Owed::of(
                gate_fact(Looked::No, false, false),
                "the gates were not judged".into(),
            ),
            Some(Err(why)) => Owed::of(gate_fact(Looked::Failed, false, false), why.clone()),
            Some(Ok((lines, _, _, _))) => {
                let found = lines.iter().find(|g| &g.id == id);
                let fact = gate_fact(Looked::Read, found.is_some(), found.is_some_and(|g| g.met));
                match found {
                    Some(g) if fact == Fact::Met => Owed {
                        waived: g.waived.iter().cloned().collect(),
                        ..Owed::met()
                    },
                    Some(g) => Owed::of(fact, g.line.clone()),
                    None => Owed::of(fact, gates::undefined(id)),
                }
            }
        },
    }
}

/// `tasks.ended` (#989): a host that keeps no tasks lists none.
fn tasks_ended(running: &[String]) -> Owed {
    let fact = if running.is_empty() {
        Fact::Met
    } else {
        Fact::Unmet
    };
    let text = format!(
        "a background task still runs ({}); stop it with the task tool, or wait for it",
        running.join(", ")
    );
    Owed::of(fact, text)
}
