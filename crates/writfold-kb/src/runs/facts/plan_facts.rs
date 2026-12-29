//! Plan-derived facts (`step.met`, `step.settled`, `plan.fresh`,
//! `run.closed-when-done`) owned by `run` (#1394).
use crate::gate::waived::Waived;
use crate::index::query::Rec;
use crate::plan::fold::{Graph, Step};
use crate::plan::judge::Gate;
use crate::plan::premise::{self, JudgedPremise, Now};
use crate::plan::{self, Loaded, show};
use crate::runs::policy;
use crate::session::Session;
use std::path::Path;
use writfold_core::guard::Fact;
use writfold_core::guard::require::Looked;
use writfold_core::pin::Pin;
use writfold_core::plan::{Node, met_all, premise::stale};
use writfold_core::planfresh::plan_fact;

/// What `step.met` and `step.settled` read from the run's plan.
pub struct StepStatus {
    pub read: Looked,
    pub planned: bool,
    pub current: bool,
    pub owed: usize,
    pub spent: bool,
    pub text: String,
}

/// What `plan.fresh` reads from the run's plan.
#[derive(Clone, Debug)]
pub struct PlanFreshStatus {
    pub fact: Fact,
    pub text: String,
    pub waived: Vec<Waived>,
}

/// What `run.closed-when-done` reads from the run's plan and policy.
#[derive(Clone, Debug)]
pub struct ClosedStatus {
    pub done: Fact,
    pub policy: Option<policy::RunPolicy>,
}

/// Read the plan's current step for `step.met` and `step.settled`.
pub fn read_step(session: &Session<'_>, rec: &Rec, cwd: &Path) -> StepStatus {
    let failed = |text: String| StepStatus {
        read: Looked::Failed,
        planned: true,
        current: true,
        owed: 0,
        spent: false,
        text,
    };
    let loaded = match Loaded::open(session, Some(&rec.id), None, cwd) {
        Ok(loaded) => loaded,
        Err(e) => return failed(format!("cannot read the plan ({e})")),
    };
    let planned = loaded.graph.planned();
    let Some(at) = loaded.graph.current().filter(|_| planned) else {
        return StepStatus {
            read: Looked::Read,
            planned,
            current: loaded.graph.current().is_some(),
            owed: 0,
            spent: false,
            text: String::new(),
        };
    };
    let judged = match loaded.judged(session) {
        Ok(Some(judged)) => judged,
        Ok(None) => return failed("no subject repository here to judge the step".into()),
        Err(e) => return failed(format!("cannot judge the step ({e})")),
    };
    let gates = judged.get(at).map(Vec::as_slice).unwrap_or_default();
    let owed: Vec<&Gate> = gates.iter().filter(|g| !g.met()).collect();
    let step = &loaded.graph.steps[at];
    let text = owed.first().map_or_else(String::new, |first| {
        format!(
            "step {} owes {}; {}",
            step.id,
            show::listed(&owed),
            show::next_or_why(first)
        )
    });
    let met: Vec<bool> = gates.iter().map(Gate::met).collect();
    let (spent, text) = looping(&loaded.graph, step, (gates, &met), text);
    StepStatus {
        read: Looked::Read,
        planned: true,
        current: true,
        owed: owed.len(),
        spent,
        text,
    }
}

fn looping(
    graph: &Graph,
    step: &Step,
    (gates, met): (&[Gate], &[bool]),
    text: String,
) -> (bool, String) {
    use writfold_core::plan::round::{Exit, Next, exit, next};
    let Some(b) = plan::rounds::bounds(step) else {
        return (false, text);
    };
    let rounds = graph.rounds(step);
    let judged: Vec<bool> = gates.iter().map(Gate::judged).collect();
    let spent = matches!(exit(&b, rounds, met), Exit::Spent);
    match next(&b, rounds, met, &judged) {
        Next::Again => {
            let owes = text.split("; next:").next().unwrap_or_default();
            let again = format!(
                "next: writfold kb plan again (round {} of at most {})",
                rounds + 1,
                b.max
            );
            (spent, format!("{owes}; {again}"))
        }
        Next::Advance | Next::Judge(_) | Next::Report => (spent, text),
    }
}

/// Read `plan.fresh` for `rec` at `cwd`.
pub fn read_plan_fresh(session: &Session<'_>, rec: &Rec, cwd: &Path) -> PlanFreshStatus {
    let failed = |why| PlanFreshStatus {
        fact: plan_fact(Looked::Failed, 0, 0),
        text: why,
        waived: Vec::new(),
    };
    let loaded = match Loaded::open(session, Some(&rec.id), None, cwd) {
        Ok(loaded) => loaded,
        Err(e) => return failed(format!("cannot read the plan ({e})")),
    };
    let graph = &loaded.graph;
    if let Some((path, why)) = graph.invalid.first() {
        return failed(format!("cannot read the plan ({path}: {why})"));
    }
    let members: Vec<_> = graph
        .steps
        .iter()
        .enumerate()
        .filter(|(_, s)| s.done.is_some() && !graph.superseded(&s.path))
        .collect();
    let mut account = Account::default();
    if members.is_empty() {
        return account.finish();
    }
    let judgments = match loaded.judged(session) {
        Ok(Some(rows)) => Ok(rows),
        Ok(None) => Err("no subject repository here".to_owned()),
        Err(e) => Err(format!("cannot judge the plan's gates ({e})")),
    };
    for (i, step) in members {
        let gates = judgments
            .as_deref()
            .map_err(String::as_str)
            .and_then(|rows| {
                rows.get(i)
                    .map(Vec::as_slice)
                    .ok_or("missing gate judgment")
            });
        account.record(step, gates);
    }
    account.finish()
}

/// Read plan completion and run-close requirements for `run.closed-when-done`.
pub fn read_closed(session: &Session<'_>, rec: &Rec, cwd: &Path) -> Result<ClosedStatus, String> {
    let loaded = Loaded::open(session, Some(&rec.id), None, cwd)
        .map_err(|e| format!("the plan cannot be read: {e}"))?;
    let found = policy::read(&session.ws.root)?;
    let done = match (loaded.graph.planned(), loaded.graph.current()) {
        (true, None) => Fact::Met,
        (true, Some(_)) => Fact::Unmet,
        (false, _) if found.is_none() => {
            return Err("the run has no plan and there is no run policy".into());
        }
        (false, _) => Fact::Unmet,
    };
    Ok(ClosedStatus {
        done,
        policy: found,
    })
}

#[derive(Default)]
pub(crate) struct Account {
    pub(crate) stale: Vec<String>,
    pub(crate) doubts: Vec<String>,
    pub(crate) unread: usize,
    pub(crate) waived: Vec<Waived>,
}

impl Account {
    pub(crate) fn record(&mut self, step: &Step, judgment: Result<&[Gate], &str>) {
        let mut doubts = Vec::new();
        let gates = match judgment {
            Ok(gates) => {
                if !gates.iter().map(|g| &g.id).eq(&step.gates) {
                    doubts.push(format!("incomplete gate judgment for step {}", step.path));
                }
                gates
            }
            Err(why) => {
                doubts.push(format!("cannot judge step {}: {why}", step.path));
                &[]
            }
        };
        let facts: Vec<_> = gates.iter().map(Gate::fact).collect();
        let told = told_premises(step, &mut doubts);
        let pins: Vec<_> = told.iter().map(|j| j.pin).collect();
        let node = Node {
            done: true,
            skipped: step.skipped.is_some(),
        };
        if stale(&node, &met_all(&facts), false, &pins) {
            self.stale.push(witness(step, gates, &told));
        } else if !doubts.is_empty() {
            self.unread += 1;
        }
        if !doubts.is_empty() {
            self.doubts.push(doubts.join("; "));
        }
        for waiver in gates.iter().flat_map(|gate| &gate.waived) {
            if !self.waived.contains(waiver) {
                self.waived.push(waiver.clone());
            }
        }
    }

    pub(crate) fn finish(self) -> PlanFreshStatus {
        let fact = plan_fact(Looked::Read, self.stale.len(), self.unread);
        let mut text = Vec::new();
        for (word, steps) in [("stale", self.stale), ("unread", self.doubts)] {
            if let Some((first, rest)) = steps.split_first() {
                let more = match rest.len() {
                    0 => String::new(),
                    1 => format!(" (and 1 more {word} step; writfold kb plan status)"),
                    n => format!(" (and {n} more {word} steps; writfold kb plan status)"),
                };
                text.push(format!("{first}{more}"));
            }
        }
        PlanFreshStatus {
            fact,
            text: text.join("; "),
            waived: if fact == Fact::Met {
                self.waived
            } else {
                Vec::new()
            },
        }
    }
}

fn told_premises<'a>(step: &'a Step, doubts: &mut Vec<String>) -> Vec<&'a JudgedPremise> {
    let mut told = Vec::new();
    for recorded in step.done.iter().flat_map(|(_, d)| &d.premises) {
        match step.premised.iter().find(|j| &j.recorded == recorded) {
            Some(j) if !matches!(j.now, Now::Unreadable) => told.push(j),
            other => {
                let why = if other.is_none() {
                    "missing judgment"
                } else {
                    "unreadable"
                };
                doubts.push(format!(
                    "cannot read premise {} of step {} ({why})",
                    recorded.record, step.path
                ));
            }
        }
    }
    told
}

fn witness(step: &Step, gates: &[Gate], told: &[&JudgedPremise]) -> String {
    let owed: Vec<_> = gates.iter().filter(|g| !g.met()).collect();
    let mut parts = Vec::new();
    if !owed.is_empty() {
        parts.push(show::listed(&owed));
    }
    parts.extend(
        told.iter()
            .filter(|j| j.pin != Pin::Held)
            .map(|j| format!("premise {} [{}]", j.recorded.record, premise::word(j))),
    );
    let next = owed
        .first()
        .map(|g| show::next_or_why(g))
        .filter(|next| !next.contains("--by WHO"))
        .unwrap_or_else(|| "next: writfold kb plan status".into());
    format!(
        "step {} is done but no longer holds: {}; {next}",
        step.path,
        parts.join(", ")
    )
}
