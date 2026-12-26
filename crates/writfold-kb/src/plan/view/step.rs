//! One step of the view, from the fold, its records and its gates as they
//! were judged.
use crate::emit::Row;
use crate::plan::fold::{Graph, Step as Folded};
use crate::plan::judge::Gate as Judged;
use crate::plan::premise::{self, Now};
use crate::plan::rounds;
use std::path::Path;
use writfold_core::gate::{Standing, State as Checked};
use writfold_core::pin::Pin;
use writfold_core::plan::round::{Exit, exit};
use writfold_core::policy::{self, Close, How as Met};
use writfold_domain::plan_view::{Closed, Gate, How, Premise, Ran, Rounds, State, Step};

fn met_as(standing: &str) -> Met {
    match standing {
        "waived" => Met::Waived,
        "attested" => Met::Attested,
        _ => Met::Passed,
    }
}

fn closed(step: &Folded) -> Closed {
    let met: Vec<Met> = (step.done.iter())
        .flat_map(|(_, d)| d.met.iter().map(|m| met_as(&m.standing)))
        .collect();
    match policy::close(true, false, &met) {
        Close::Waived => Closed::Waived,
        Close::Attested => Closed::Attested,
        _ => Closed::Passed,
    }
}

fn how(step: &Folded, current: bool) -> How {
    match (&step.done, &step.skipped) {
        (Some((_, done)), _) => How::Done {
            closed: closed(step),
            recorded: done.recorded.clone(),
        },
        (None, Some((_, skip))) => How::Skipped {
            reason: skip.reason.clone(),
            by: skip.by.clone(),
            recorded: skip.recorded.clone(),
        },
        (None, None) if current => How::Current,
        (None, None) => How::Later,
    }
}

fn state(standing: Option<Standing>) -> State {
    match standing {
        None => State::Undefined,
        Some(Standing::Attested) => State::Attested,
        Some(Standing::Waived) => State::Waived,
        Some(Standing::Checked(checked)) => match checked {
            Checked::Open => State::Open,
            Checked::Satisfied => State::Satisfied,
            Checked::Stale => State::Stale,
            Checked::Failed => State::Failed,
            Checked::Unknown => State::Unknown,
        },
    }
}

/// The gates of `step`: as `judged` has them; of an open step that is not
/// current, or one skipped, named only; else not read yet.
fn gates(step: &Folded, current: bool, judged: Option<&[Judged]>) -> Vec<Gate> {
    let owes = current || step.done.is_some();
    let at_close = |id: &str| {
        let (_, done) = step.done.as_ref()?;
        let met = done.met.iter().find(|m| m.gate == id)?;
        Some(match met_as(&met.standing) {
            Met::Waived => Closed::Waived,
            Met::Attested => Closed::Attested,
            Met::Passed => Closed::Passed,
        })
    };
    (step.gates.iter())
        .map(|id| {
            let found = judged.and_then(|all| all.iter().find(|g| &g.id == id));
            let Some(gate) = found.filter(|_| owes) else {
                return Gate {
                    id: id.clone(),
                    state: match owes && judged.is_none() {
                        true => State::Judging,
                        false => State::Later,
                    },
                    met: false,
                    evidence: None,
                    ran: None,
                    at_close: at_close(id),
                    covered: None,
                    delivery: None,
                    said: false,
                };
            };
            Gate {
                id: id.clone(),
                state: state(gate.standing),
                met: gate.met(),
                evidence: gate.evidence.clone(),
                ran: None,
                at_close: at_close(id),
                covered: gate.counts,
                delivery: gate.delivery.as_ref().map(|d| d.summary.clone()),
                said: gate.class == "attested",
            }
        })
        .collect()
}

fn premises(step: &Folded) -> Vec<Premise> {
    let short = |blob: &str| blob.chars().take(8).collect::<String>();
    (step.premised.iter())
        .filter(|j| j.pin != Pin::Held)
        .map(|j| Premise {
            record: j.recorded.record.clone(),
            word: premise::word(j),
            recorded: short(&j.recorded.blob),
            now: match &j.now {
                Now::At { blob, .. } => Some(short(blob)),
                _ => None,
            },
        })
        .collect()
}

fn looped(graph: &Graph, step: &Folded, judged: &[Gate]) -> Option<Rounds> {
    let bounds = rounds::bounds(step)?;
    let round = graph.rounds(step);
    let read = judged
        .iter()
        .all(|g| !matches!(g.state, State::Later | State::Judging));
    let met: Vec<bool> = judged.iter().map(|g| g.met).collect();
    Some(Rounds {
        round,
        max: bounds.max,
        min: bounds.min,
        spent: read && step.done.is_none() && matches!(exit(&bounds, round, &met), Exit::Spent),
    })
}

pub(super) fn of(graph: &Graph, step: &Folded, current: bool, judged: Option<&[Judged]>) -> Step {
    let gates = gates(step, current, judged);
    let record = (step.done.as_ref().map(|(path, _)| path))
        .or_else(|| step.skipped.as_ref().map(|(path, _)| path))
        .unwrap_or(&step.splice);
    Step {
        path: step.path.clone(),
        name: step.id.clone(),
        depth: u8::try_from(crate::plan::fold::depth(&step.path).saturating_sub(1))
            .unwrap_or(u8::MAX),
        how: how(step, current),
        stale: false,
        premises: premises(step),
        rounds: looped(graph, step, &gates),
        round: graph.places(&step.path).last().map(|place| place.round),
        superseded: graph.superseded(&step.path),
        gates,
        flags: Vec::new(),
        next: None,
        record: record.clone(),
    }
}

/// What `plan status` flags on the step's row, and its `next:` command.
pub(super) fn flagged(step: &mut Step, row: &Row) {
    step.stale = row.flags.iter().any(|f| f == "stale");
    step.flags = (row.flags.iter())
        .filter(|f| !matches!(f.as_str(), "stale" | "skipped"))
        .cloned()
        .collect();
    if step.how == How::Current {
        step.next = (row.more.iter())
            .find(|m| m.label == "next")
            .map(|m| m.text.clone());
    }
}

/// How a gate's command ran, where its evidence is a receipt of the run.
pub(super) fn receipts(step: &mut Step, kb: &Path, run: &str) {
    for gate in &mut step.gates {
        let Some(path) = &gate.evidence else {
            continue;
        };
        let name = path.rsplit('/').next().unwrap_or_default();
        let receipt = crate::files::text(kb.join(path))
            .ok()
            .and_then(|text| crate::gate::receipt::parse(&text, run, name).ok());
        gate.ran = receipt.map(|r| {
            use writfold_core::gate::Ending;
            Ran {
                argv: r.argv,
                exit: r.exit_code,
                ending: match r.ending {
                    Ending::Exited(_) => "exit",
                    Ending::Signaled => "signal",
                    Ending::TimedOut => "timeout",
                    Ending::Error => "error",
                }
                .into(),
                duration_ms: r.duration_ms,
                recorded: r.recorded,
            }
        });
    }
}
