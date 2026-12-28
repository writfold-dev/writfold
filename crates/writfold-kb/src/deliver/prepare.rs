//! `deliver prepare`: the candidate directory, written whole, and the note
//! when an older live, unbound candidate of the mode exists (this one now
//! decides).
use super::candidate::{self, Prepare};
use super::{open_run, step, withdraw};
use crate::error::{KbError, Result};
use crate::index::query::Rec;
use crate::place::Place;
use crate::plan::recheck::{Decided, epoch_guard, guard};
use crate::runs;
use crate::session::Session;

/// `deliver prepare`: the candidate directory, written whole.
pub(super) fn prepare(
    session: Session<'_>,
    request: &Place,
    probe: crate::write::Probe,
    p: &Prepare,
    state: &std::path::Path,
) -> Result<(Rec, String, Vec<String>)> {
    let root = session.ws.root.clone();
    let rec = open_run(&session, p.run.as_deref(), true)?;
    let run_dir = runs::dir(&rec);
    let mut ops = Vec::new();
    let step = if p.invocation.is_some() {
        let graph = crate::plan::fold::read(&root, &run_dir, &rec.id);
        graph.resolved()?;
        let Some(current) = graph
            .current()
            .and_then(|i| graph.steps.get(i))
            .map(|s| s.path.clone())
        else {
            return Err(KbError::Refused(format!(
                "--invocation binds the report to the run's current step, and {} has none; next: writfold kb plan use <template>",
                rec.id
            )));
        };
        ops.push(guard(&run_dir, &rec.id, Decided::Current(current.clone())));
        ops.push(epoch_guard(&run_dir, &rec.id, graph.tip.as_deref()));
        Some(current)
    } else {
        None
    };
    let at = ((rec.id.as_str(), run_dir.as_str()), step.as_deref());
    let (op, id) = candidate::plan(&root, &request.cwd, p, at, session.now)?;
    let older = older(&root, &rec, &p.mode);
    let ws = session.ws;
    drop(session);
    ops.push(op);
    crate::write::apply(ws, state, "deliver prepare", &ops, probe)?;
    let notes = vec![format!(
        "prepared {run_dir}/{}/{id}/{}: the exact payload; nothing is sent",
        candidate::DIR,
        candidate::PAYLOAD
    )];
    Ok((rec, id, notes.into_iter().chain(older).collect()))
}

/// The note `deliver prepare` adds when the run already has a live,
/// unbound candidate of the mode: the new one now decides.
fn older(root: &std::path::Path, rec: &Rec, mode: &str) -> Option<String> {
    let run_dir = runs::dir(rec);
    let cands = candidate::list(root, &run_dir, &rec.id);
    let withdrawn = withdraw::ids(root, &cands, &rec.id);
    let bound: Vec<String> = crate::plan::delivery::bound_steps(root, &run_dir, &rec.id)
        .ok()?
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let c = step::of_mode(&cands, mode)
        .into_iter()
        .rev()
        .find(|c| !withdrawn.contains(&c.id) && !bound.contains(&c.id))?;
    Some(format!(
        "{} is an older {mode} candidate; this one now decides. Withdraw the older one if it is not meant: writfold kb deliver withdraw {} --reason TEXT --by WHO {}",
        c.id,
        c.id,
        crate::emit::run_arg(&rec.id)
    ))
}
