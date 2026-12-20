//! The plan's current step as two requirements (`step.met` and
//! `step.settled`), read from the run's plan.
use super::{Facts, Owed};
use crate::plan::{self, Loaded};
use crate::session::Session;
use std::path::Path;
use writfold_core::guard::require::{Looked, settled_fact, step_fact};

/// The plan's current step: met when it owes nothing (or there is no
/// plan, or every step is closed).
/// A second `Looked` (kernel types carry no derives).
fn again(read: &Looked) -> Looked {
    match read {
        Looked::No => Looked::No,
        Looked::Failed => Looked::Failed,
        Looked::Read => Looked::Read,
    }
}

/// The same fact as `step.met` and `step.settled` would read it.
fn both(
    read: Looked,
    (planned, current, owed): (bool, bool, usize),
    spent: bool,
    text: String,
) -> (Owed, Owed) {
    let settled_text = match spent {
        true => "the current step is a spent loop: stop and report".to_owned(),
        false => text.clone(),
    };
    (
        Owed::of(step_fact(again(&read), planned, current, owed), text),
        Owed::of(
            settled_fact(read, planned, current, owed, spent),
            settled_text,
        ),
    )
}

/// For a loop step: whether it is spent, and the nudge's text naming the
/// loop's own next move ([`writfold_core::plan::round::next`]).
fn looping(
    graph: &plan::fold::Graph,
    step: &plan::fold::Step,
    (gates, met): (&[plan::judge::Gate], &[bool]),
    text: String,
) -> (bool, String) {
    use writfold_core::plan::round::{Exit, Next, exit, next};
    let Some(b) = plan::rounds::bounds(step) else {
        return (false, text);
    };
    let rounds = graph.rounds(step);
    let judged: Vec<bool> = gates.iter().map(plan::judge::Gate::judged).collect();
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

pub(super) fn step(session: &Session<'_>, facts: &Facts, cwd: &Path) -> (Owed, Owed) {
    let failed = |text: String| both(Looked::Failed, (true, true, 0), false, text);
    let rec = match &facts.run {
        Ok(rec) => rec,
        Err(why) => return both(Looked::No, (false, false, 0), false, why.clone()),
    };
    let loaded = match Loaded::open(session, Some(&rec.id), None, cwd) {
        Ok(loaded) => loaded,
        Err(e) => return failed(format!("cannot read the plan ({e})")),
    };
    let planned = loaded.graph.planned();
    let Some(at) = loaded.graph.current().filter(|_| planned) else {
        let current = loaded.graph.current().is_some();
        return both(Looked::Read, (planned, current, 0), false, String::new());
    };
    let judged = match loaded.judged(session) {
        Ok(Some(judged)) => judged,
        Ok(None) => return failed("no subject repository here to judge the step".into()),
        Err(e) => return failed(format!("cannot judge the step ({e})")),
    };
    let gates = judged.get(at).map(Vec::as_slice).unwrap_or_default();
    let owed: Vec<&plan::judge::Gate> = gates.iter().filter(|g| !g.met()).collect();
    let step = &loaded.graph.steps[at];
    let text = owed.first().map_or_else(String::new, |first| {
        format!(
            "step {} owes {}; {}",
            step.id,
            plan::show::listed(&owed),
            plan::show::next_or_why(first)
        )
    });
    let met: Vec<bool> = gates.iter().map(plan::judge::Gate::met).collect();
    let (spent, text) = looping(&loaded.graph, step, (gates, &met), text);
    both(Looked::Read, (true, true, owed.len()), spent, text)
}
