//! Goal stop evaluation (#1600, #1602, #1603, #1652): evaluates Words,
//! Command, Gate, Gates, and Plan checks and routes the verdict through
//! Core's proved `native::goal::{owes, stop}`.
use super::{How, Owed, Shared, Witness, to_kernel_snap};
use std::path::Path;
use writfold_core::guard::{Decision, Fact};
use writfold_core::native::goal::{self as gk, Evidence};
use writfold_harness_view::goal::{Check, Stated};
use writfold_kb::plan::goal_check;
use writfold_kb::workspace::Workspace;

type StopOutcome = (Evidence, Option<How>, String);

impl Shared {
    /// Stop check without KB consults (for unit tests and Words/Command goals).
    #[cfg(test)]
    pub fn at_stop(&self) -> Option<Owed> {
        self.evaluate_stop(None, false)
    }

    /// Full stop check with KB gate/plan consults (#1602, #1603, #1652),
    /// routed through `native::goal::{owes, stop, step}`.
    pub fn at_stop_in(&self, ws: &Workspace, cwd: &Path, now: i64, waiting: bool) -> Option<Owed> {
        self.evaluate_stop(Some((ws, cwd, now)), waiting)
    }

    fn evaluate_stop(&self, kb: Option<(&Workspace, &Path, i64)>, waiting: bool) -> Option<Owed> {
        let (stated, kernel, witness, handed_over) = {
            let state = self.state();
            (
                state.open.clone()?,
                state.kernel,
                state.witness,
                state.handed_over,
            )
        };
        let (evidence, reached_how, why) = match stated.effective_check() {
            Check::Words => (
                unmet(),
                None,
                "it ended its turn and did not ask you whether the goal is reached".to_owned(),
            ),
            Check::Command(ref command) => check_command(command, witness),
            Check::Gate(ref id) => check_gate_target(&stated, Some(id), kb),
            Check::Gates => check_gate_target(&stated, None, kb),
            Check::Plan => check_plan_target(&stated, kb),
        };
        let waiting = gk::has_open_work(waiting, handed_over, false);
        let owed = gk::owes(&kernel, evidence, waiting);
        if gk::stop(Decision::Pass, owed) == Decision::Pass {
            if let Some(how) = reached_how
                && let Some(ended) = self.end(how)
            {
                self.keep(ended);
            }
            return None;
        }
        Some(Owed {
            words: stated.shown().to_owned(),
            why,
            ways: ways(&stated),
        })
    }
}

fn unmet() -> Evidence {
    Evidence {
        fact: Fact::Unmet,
        fresh: false,
    }
}

fn check_command(command: &str, witness: Witness) -> StopOutcome {
    match (witness.ran, witness.after) {
        (Some((call, _, true)), None) => (
            Evidence {
                fact: Fact::Met,
                fresh: true,
            },
            Some(How::Passed(call)),
            String::new(),
        ),
        (None, _) => {
            let why = match witness.elsewhere {
                Some(call) => format!(
                    "{command} ran in another folder than the session's · #{call}: run it there"
                ),
                None => format!("{command} has not been run since the goal was set"),
            };
            (unmet(), None, why)
        }
        (Some((call, _, true)), Some(after)) => (
            unmet(),
            None,
            format!(
                "{command} passed in #{call}, but #{after} came after it: it has to be the last call"
            ),
        ),
        (Some((call, exit, _)), _) => {
            let why = match exit {
                Some(exit) => format!("{command} ended with exit {exit} · #{call}"),
                None => format!("{command} did not pass · #{call}"),
            };
            (unmet(), None, why)
        }
    }
}

fn check_gate_target(
    stated: &Stated,
    gate_id: Option<&str>,
    kb: Option<(&Workspace, &Path, i64)>,
) -> StopOutcome {
    let Some((ws, cwd, now)) = kb else {
        let label = match gate_id {
            Some(id) => format!("gate:{id}"),
            None => "owed gates".to_owned(),
        };
        return (unmet(), None, format!("{label} could not be checked"));
    };
    let rep = goal_check::check_gates(
        ws,
        cwd,
        stated.run.as_deref(),
        gate_id,
        stated.approved_at,
        now,
    );
    let ev = Evidence {
        fact: rep.fact,
        fresh: rep.fresh,
    };
    let met = ev.fact == Fact::Met && ev.fresh;
    let how = met.then(|| match gate_id {
        Some(id) => How::Gates(format!("gate:{id} passed ({})", rep.receipts.join(", "))),
        None => How::Gates(format!("all gates passed ({})", rep.receipts.join(", "))),
    });
    let why = match gate_id {
        Some(id) => rep
            .details
            .first()
            .cloned()
            .unwrap_or_else(|| format!("gate:{id} has not passed after approval")),
        None => rep.details.join("; "),
    };
    (ev, how, why)
}

fn check_plan_target(stated: &Stated, kb: Option<(&Workspace, &Path, i64)>) -> StopOutcome {
    let Some((ws, cwd, now)) = kb else {
        return (
            unmet(),
            None,
            "the run's plan could not be checked".to_owned(),
        );
    };
    let Some(snap) = &stated.plan_snap else {
        return (
            unmet(),
            None,
            "the approved plan snapshot is missing".to_owned(),
        );
    };
    let folded = goal_check::fold_plan(ws, cwd, stated.run.as_deref(), now);
    let ksnap = to_kernel_snap(snap);
    let fact = folded.fact(&ksnap);
    let reached = folded.reached(&ksnap);
    let ev = Evidence {
        fact,
        fresh: reached,
    };
    let sentence = folded.verdict_sentence(&ksnap);
    let how = reached.then(|| How::Plan(sentence.clone()));
    (ev, how, sentence)
}

pub(super) fn ways(stated: &Stated) -> String {
    let reached = match stated.effective_check() {
        Check::Words => {
            "if it is reached, call ask with \"goal\": true and say why in the question (the \
                 options you give are not shown)"
                .to_owned()
        }
        Check::Command(command) => {
            format!(
                "it is reached when this exits 0 as your last call, run as it stands: {command}"
            )
        }
        Check::Gate(id) => {
            format!("it is reached when gate:{id} passes with a fresh receipt filed after approval")
        }
        Check::Gates => {
            "it is reached when every owed gate passes with a fresh receipt filed after approval"
                .to_owned()
        }
        Check::Plan => {
            "it is reached when every step of the run's plan closes with its checks as approved"
                .to_owned()
        }
    };
    format!(
        "{reached}; to wait for an outside job, run the command that watches it; if you lack \
         something only the operator has, ask"
    )
}
