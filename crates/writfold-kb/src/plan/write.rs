//! The plan's closing writes, each one create-new event through the write
//! protocol ([`crate::write::atomic`]): `plan advance` (a `done-` record naming what met each gate) and `plan
//! skip` (a `skip-` record with a reason); the splices are in
//! [`super::splice`]. An event's file name follows
//! from what it is about, so two sessions cannot both advance one step:
//! the second finds the file and is refused as a write conflict.
use super::event::{self, Done, Event, Met, Skip};
use super::recheck::{Decided, mutation};
use super::{Loaded, PlanVerb, judge, required, show};
use crate::emit::Answers as _;
use crate::emit::{Answer, Output};
use crate::error::{KbError, Result};
use crate::place::Place;
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use crate::write::Op;
use crate::{runs, time};
use writfold_core::plan::{GateFact, Refusal, advance as advance_kernel};

/// Refuse plan writes on a closed run: the sidecar's state wins over the
/// manifest's ([`writfold_core::plan::recheck::writable`]).
pub(super) fn open_run(loaded: &Loaded, session: &Session<'_>) -> Result<()> {
    match writable(loaded, session) {
        false => Err(KbError::Refused(format!(
            "run {} is closed; reopen it with status {} --set open",
            loaded.rec.id, loaded.rec.id
        ))),
        true => Ok(()),
    }
}

/// Whether the run takes plan writes
/// ([`writfold_core::plan::recheck::writable`]).
pub(super) fn writable(loaded: &Loaded, session: &Session<'_>) -> bool {
    let closed = |state: &str| state == "closed";
    let folded = runs::folded(session, &loaded.rec);
    let sidecar = if folded.has_changes {
        Some(closed(folded.word()))
    } else {
        runs::sidecar(session, &loaded.rec)
            .and_then(|(_, map)| map.get("state")?.as_str().map(closed))
    };
    let manifest = loaded.rec.status.as_deref().map(closed);
    writfold_core::plan::recheck::writable(sidecar, manifest)
}

pub(super) fn apply(ws: &Workspace, probe: crate::write::Probe, ops: &[Op]) -> Result<()> {
    let state = ws
        .repo
        .as_ref()
        .map(|r| r.git_dir.join("writfold"))
        .ok_or_else(|| KbError::Refused("plans need a KB under Git".into()))?;
    crate::write::apply(ws, &state, "plan", ops, probe)
}

/// Answer after a write: the plan as it now stands.
pub(super) fn answer(
    ws: &Workspace,
    tool: &GitTool,
    request: &Place,
    (verb, run, repo): (&str, &str, Option<&std::path::Path>),
    notes: Vec<String>,
    now: i64,
) -> Result<Output> {
    let session = Session::open(ws, Some(tool), false, now)?;
    let loaded = Loaded::open(&session, Some(run), repo, &request.cwd)?;
    let mut answer = super::status::status(&session, &loaded, false)?;
    answer.notes.splice(0..0, notes);
    answer
        .notes
        .push("written to the KB work tree; commit it to share it".into());
    let frame = crate::gate::frame(request, verb, vec![run.to_owned()]);
    session.emit(&answer, &frame)
}

/// `plan advance`: the current step's gates, judged now, each met, or a
/// refusal (exit 3) naming what it owes, first owed gate first.
pub(super) fn advance(
    ws: &Workspace,
    tool: &GitTool,
    request: &Place,
    probe: crate::write::Probe,
    (run, repo): (Option<&str>, Option<&std::path::Path>),
    now: i64,
) -> Result<Output> {
    let session = Session::open(ws, Some(tool), false, now)?;
    let loaded = Loaded::open(&session, run, repo, &request.cwd)?;
    open_run(&loaded, &session)?;
    let graph = &loaded.graph;
    if !writfold_core::plan::part::admits_work(graph.whole()) {
        return Err(KbError::Refused(graph.part.refusal(&loaded.rec.id)));
    }
    if !graph.planned() {
        return Err(KbError::Refused(format!(
            "run {} has no plan: writfold kb plan set <template>",
            loaded.rec.id
        )));
    }
    let at = graph.current().unwrap_or(graph.steps.len());
    let step = graph.steps.get(at);
    let gates: Vec<judge::Gate> = match step {
        Some(s) if !s.gates.is_empty() => loaded
            .judged(&session)?
            .and_then(|mut all| (at < all.len()).then(|| all.swap_remove(at)))
            .ok_or_else(|| KbError::Refused("no subject repository to judge the step's gates: run inside one, or pass --repo DIR".into()))?,
        _ => Vec::new(),
    };
    let facts: Vec<GateFact> = gates.iter().map(judge::Gate::fact).collect();
    loop_rounds(graph, at, &facts)?;
    let step = match (advance_kernel(&graph.nodes(), at, &facts), step) {
        (Ok(()), Some(step)) => step,
        (Err(Refusal::Owed(first)), Some(step)) => {
            let frame = crate::gate::frame(request, "plan-advance", vec![loaded.rec.id.clone()]);
            return session.emit(&refused(step, &gates, first, &loaded.rec.id), &frame);
        }
        _ => {
            return Err(KbError::Refused(format!(
                "run {} has no current step: every step is done or skipped",
                loaded.rec.id
            )));
        }
    };
    let premises = super::premise::record(&session, step)?;
    complete_guard(ws, &loaded, at)?;
    let run_dir = runs::dir(&loaded.rec);
    let saw = runs::state::saw_entries(&ws.root, &run_dir);
    let done = done(step, &gates, (&loaded, premises, saw), now);
    let bytes = event::bytes_at(&loaded.rec.id, &done, loaded.graph.tip.as_deref());
    let path = format!(
        "{run_dir}/{}/{}",
        event::DIR,
        event::unique_name(&done, &bytes)
    );
    let decided = Decided::Current(step.path.clone());
    let ops = [
        mutation(&loaded, decided),
        Op::Create {
            path: path.clone(),
            bytes,
        },
    ];
    let run_id = loaded.rec.id.clone();
    drop(session);
    apply(ws, probe, &ops)?;
    let notes = vec![format!("recorded {path}")];
    answer(
        ws,
        tool,
        request,
        ("plan-advance", &run_id, repo),
        notes,
        now,
    )
}

/// A loop step is advanced only after its `min` rounds
/// ([`writfold_core::plan::round::advance_check`]); every other refusal
/// is the plan kernel's, reported as before.
fn loop_rounds(graph: &super::fold::Graph, at: usize, facts: &[GateFact]) -> Result<()> {
    let Some(step) = graph.steps.get(at) else {
        return Ok(());
    };
    let Some(b) = super::rounds::bounds(step) else {
        return Ok(());
    };
    let rounds = graph.rounds(step);
    let met = writfold_core::plan::met_all(facts);
    match writfold_core::plan::round::advance_check(&graph.nodes(), at, &b, rounds, &met) {
        Err(writfold_core::plan::round::Refusal::Rounds(more)) => Err(KbError::Refused(format!(
            "not advanced: {} owes {more} more rounds ({rounds} of at least {}): writfold kb plan again",
            step.path, b.min
        ))),
        _ => Ok(()),
    }
}

/// Never file a new boundary behind the recorded beginning of this step.
/// This protects both single-event closes and the first file of a splice.
pub(super) fn checkpoint(loaded: &Loaded) -> Result<()> {
    let graph = &loaded.graph;
    if graph.tip.is_some()
        && let Some(step) = graph
            .current()
            .and_then(|i| graph.steps.get(i))
            .or_else(|| graph.steps.last())
    {
        if let Some(prev) = &step.saw.prev_saw {
            let missing = prev.iter().any(|k| {
                (k.starts_with("checkpoints/") || k.starts_with("checkpoint.md#"))
                    && !loaded.records.entry_keys.iter().any(|e| e == k)
            });
            if missing {
                return Err(KbError::Refused(format!(
                    "checkpoint history is shorter than the recorded boundary at {}; restore the missing entries before continuing",
                    step.path
                )));
            }
            return Ok(());
        }
        if step.dones.len() > 1 {
            return Ok(());
        }
        let boundary = step.end().unwrap_or(&step.begin).entries;
        if !writfold_core::reroute::segment(0, boundary, loaded.records.baseline().entries, true) {
            return Err(KbError::Refused(format!(
                "checkpoint history is shorter than the recorded boundary at {}; restore the missing entries before continuing",
                step.path
            )));
        }
    }
    Ok(())
}

/// Refuse to close the plan's last open step while a required template
/// (named by the live file or locked by the run's pin) is missing from it
/// ([`writfold_core::plan::close_check`]).
pub(super) fn complete_guard(ws: &Workspace, loaded: &Loaded, at: usize) -> Result<()> {
    checkpoint(loaded)?;
    let mut nodes = loaded.graph.nodes();
    if let Some(node) = nodes.get_mut(at) {
        node.done = true;
    }
    let last_open = writfold_core::plan::current(&nodes).is_none();
    let repo = loaded
        .subject
        .as_ref()
        .map(|s| (s.top.as_path(), s.name.as_str()));
    let required = required::find(&ws.root, repo)?;
    let (pins, _) = super::pin::read(&ws.root, &runs::dir(&loaded.rec), &loaded.rec.id);
    let pending = super::pin::leftover(&ws.root, &pins);
    if !writfold_core::reroute::settled(pending, true, true) {
        return Err(KbError::Refused(
            "an interrupted splice is still pending; retry it before closing this step".into(),
        ));
    }
    let mut names: Vec<String> = (required.start.iter())
        .chain(&required.end)
        .cloned()
        .collect();
    let locked = super::pin::required_in_force(&pins);
    names.extend(
        (locked.iter().flat_map(|(_, r)| &r.unskippable))
            .filter(|n| !required.start.contains(n) && !required.end.contains(n))
            .cloned(),
    );
    let present = super::summary::required_present(&loaded.graph, &names);
    match writfold_core::plan::close_check(last_open, &present).and_then(|i| names.get(i)) {
        None => Ok(()),
        Some(name) => {
            let end = if required.end.contains(name) {
                "end"
            } else {
                "required"
            };
            let end = if required.start.contains(name) {
                "start"
            } else {
                end
            };
            Err(KbError::Refused(format!(
                "not advanced: the plan cannot complete without its required {end} step {name} ({}); add it with writfold kb plan use {name}",
                required.source.as_deref().unwrap_or("required.toml")
            )))
        }
    }
}

/// The answer of a refused advance (exit 3): the step and what it owes.
fn refused(step: &super::fold::Step, gates: &[judge::Gate], first: usize, run: &str) -> Answer {
    let mut answer = Answer {
        refused: true,
        rows: vec![show::step_row(step, true, gates, (true, false), run)],
        ..Answer::default()
    };
    answer.notes.push(format!(
        "not advanced: {} owes {} (first owed: {}); nothing written",
        step.path,
        show::listed(&gates.iter().filter(|g| !g.met()).collect::<Vec<_>>()),
        gates.get(first).map_or("?", |g| g.id.as_str())
    ));
    answer
}

/// The `done-` event: what met each gate, and the run's records now.
fn done(
    step: &super::fold::Step,
    gates: &[judge::Gate],
    (loaded, premises, saw): (&Loaded, Vec<super::premise::Recorded>, Vec<String>),
    now: i64,
) -> Event {
    Event::Done(Done {
        node: step.path.clone(),
        met: gates
            .iter()
            .map(|g| Met {
                gate: g.id.clone(),
                standing: g.shown().into(),
                evidence: g.evidence.clone(),
                definition: g.definition.clone(),
                content: g.content.clone(),
            })
            .collect(),
        premises,
        saw,
        records: loaded.records.baseline(),
        recorded: time::stamp(now),
    })
}

/// `plan skip --reason --by`: close the current step without calling it done.
pub(super) fn skip(
    ws: &Workspace,
    tool: &GitTool,
    request: &Place,
    probe: crate::write::Probe,
    verb: &PlanVerb,
    now: i64,
) -> Result<Output> {
    let PlanVerb::Skip {
        reason,
        by,
        run,
        repo,
    } = verb
    else {
        return Err(KbError::Usage("plan skip".into()));
    };
    let reason = crate::gate::statement::check_text("--reason", reason)?;
    let by = crate::gate::statement::check_text("--by", by)?;
    let session = Session::open(ws, Some(tool), false, now)?;
    let loaded = Loaded::open(&session, run.as_deref(), repo.as_deref(), &request.cwd)?;
    open_run(&loaded, &session)?;
    if !writfold_core::plan::part::admits_work(loaded.graph.whole()) {
        return Err(KbError::Refused(loaded.graph.part.refusal(&loaded.rec.id)));
    }
    let at = loaded.graph.current().unwrap_or(loaded.graph.steps.len());
    let locked = loaded.graph.steps.get(at).is_some_and(|s| s.locked);
    match writfold_core::plan::skip_check(&loaded.graph.nodes(), at, locked) {
        Ok(()) => {}
        Err(writfold_core::plan::SkipRefusal::Locked) => {
            let answer = super::lock::refused(&session, &loaded, at)?;
            let frame = crate::gate::frame(request, "plan-skip", vec![loaded.rec.id.clone()]);
            return session.emit(&answer, &frame);
        }
        Err(_) => {
            return Err(KbError::Refused(format!(
                "run {} has no current step to skip",
                loaded.rec.id
            )));
        }
    }
    complete_guard(ws, &loaded, at)?;
    let step = &loaded.graph.steps[at];
    let run_dir = runs::dir(&loaded.rec);
    let saw = runs::state::saw_entries(&ws.root, &run_dir);
    let skip = Event::Skip(Skip {
        node: step.path.clone(),
        reason,
        by,
        saw,
        records: loaded.records.baseline(),
        recorded: time::stamp(now),
        author: Some(crate::author::Stamp::for_workspace(ws)),
    });
    let bytes = event::bytes_at(&loaded.rec.id, &skip, loaded.graph.tip.as_deref());
    let path = format!(
        "{run_dir}/{}/{}",
        event::DIR,
        event::unique_name(&skip, &bytes)
    );
    let decided = Decided::Current(step.path.clone());
    let ops = [
        mutation(&loaded, decided),
        Op::Create {
            path: path.clone(),
            bytes,
        },
    ];
    let run_id = loaded.rec.id.clone();
    drop(session);
    apply(ws, probe, &ops)?;
    let notes = vec![format!("recorded {path} (skipped, not done)")];
    answer(
        ws,
        tool,
        request,
        ("plan-skip", &run_id, repo.as_deref()),
        notes,
        now,
    )
}
