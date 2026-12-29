//! The facts of a run's plan for a screen (#1654), typed: the same fold,
//! the same judgment and the same rows as `plan status --gates`, over the
//! stored index as it is. It refreshes nothing, writes nothing and runs no
//! gate's command.
use super::fold::{self, Graph};
use super::{Loaded, judge, status};
use crate::emit::Row;
use crate::error::{KbError, Result};
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use std::path::Path;
use writfold_domain::plan_view::{Counts, Index, Plan, Shape};

pub use crate::index::Counted;
/// The facts this reads, for a caller that draws them.
pub use writfold_domain::plan_view::{self as facts, PlanView};

mod step;
mod templates;

/// Where the plan is read from.
pub struct From<'a> {
    /// `--kb`, or the KB found from `cwd`.
    pub kb: Option<&'a Path>,
    pub cwd: &'a Path,
    /// The harness's session: its current run is the one shown when none
    /// is named.
    pub session: Option<&'a str>,
    pub run: Option<&'a str>,
    /// Seconds since the epoch, for `ttl` checks.
    pub now: i64,
    /// The files the index is behind, as this opening of the screen
    /// counted them.
    pub counted: Option<&'a Counted>,
}

/// The plan as it stands. Without `judge` the gates are named and not
/// judged, which reads no subject file.
pub fn read(from: &From<'_>, judge: bool) -> Result<PlanView> {
    let mut ws = crate::workspace::discover(from.kb, from.cwd)?;
    ws.seat.session = crate::seat::session_id(from.session);
    if ws.repo.is_none() {
        return Err(KbError::Refused(
            "plans need a KB under Git (their events are tracked files)".into(),
        ));
    }
    let tool = GitTool::locate()?;
    let read =
        Session::stored(&ws, &tool, from.now, from.counted).and_then(|session| match session {
            Some(session) => indexed(from, &session, judge),
            None => Ok(unread(from, &ws, Index::Absent)),
        });
    match read {
        Err(KbError::NoIndex { .. }) => Ok(unread(from, &ws, Index::Absent)),
        Err(error) if crate::index::busy::unread(&error) => Ok(unread(from, &ws, Index::Unread)),
        read => read,
    }
}

/// With no index to read: the fold of the run.
fn unread(from: &From<'_>, ws: &Workspace, index: Index) -> PlanView {
    let named = from.run.map(str::to_owned);
    let run = named
        .or_else(|| crate::runs::current_in(ws))
        .unwrap_or_default();
    let shape = match run.is_empty() {
        true => Shape::NoRun,
        false => {
            let run_dir = crate::runs::dir_of(&ws.root, &run);
            let graph = fold::read(&ws.root, &run_dir, &run);
            match unplanned(&graph, ws, None) {
                Some(shape) => shape,
                None => Shape::Plan(Box::new(folded(&graph))),
            }
        }
    };
    PlanView { run, shape, index }
}

/// The shapes that are no list of steps.
fn unplanned(graph: &Graph, ws: &Workspace, repo: Option<(&Path, &str)>) -> Option<Shape> {
    if let Some(why) = &graph.obstruction {
        return Some(Shape::Unreadable { why: why.clone() });
    }
    (!graph.planned()).then(|| {
        let (templates, unreadable) = templates::defined(&ws.root, repo);
        Shape::NoPlan {
            templates,
            unreadable,
        }
    })
}

/// The plan from its events alone.
fn folded(graph: &Graph) -> Plan {
    let current = graph.current();
    let steps = graph.steps.iter().enumerate();
    Plan {
        templates: roots(graph),
        steps: steps
            .map(|(i, s)| step::of(graph, s, current == Some(i), None))
            .collect(),
        invalid: graph.invalid.clone(),
        word: String::new(),
        judged: false,
        counts: Counts::default(),
        notes: Vec::new(),
    }
}

/// The templates the plan was set from.
fn roots(graph: &Graph) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, splice, _) in &graph.splices {
        if splice.parent.is_empty() && !out.contains(&splice.template) {
            out.push(splice.template.clone());
        }
    }
    out
}

fn indexed(from: &From<'_>, session: &Session<'_>, judge: bool) -> Result<PlanView> {
    let index = match session.index {
        crate::index::IndexState::Behind(files) => Index::Behind(files),
        _ => Index::Current,
    };
    let view = |run: &str, shape| PlanView {
        run: run.to_owned(),
        shape,
        index,
    };
    let rec = match crate::gate::target(session, from.run) {
        Ok(rec) => rec,
        Err(KbError::Refused(_)) => return Ok(view("", Shape::NoRun)),
        Err(error) => return Err(error),
    };
    let graph = fold::read(&session.ws.root, &crate::runs::dir(&rec), &rec.id);
    let subject = crate::gate::locate(session, &rec, None, from.cwd)?;
    let repo = (subject.as_ref()).map(|s| (s.top.as_path(), s.name.as_str()));
    if let Some(shape) = unplanned(&graph, session.ws, repo) {
        return Ok(view(&rec.id, shape));
    }
    let loaded = Loaded::open(session, Some(&rec.id), None, from.cwd)?;
    let plan = judged(session, &loaded, judge)?;
    Ok(view(&rec.id, Shape::Plan(Box::new(plan))))
}

fn judged(session: &Session<'_>, loaded: &Loaded, judge: bool) -> Result<Plan> {
    let graph = &loaded.graph;
    let judged = match &loaded.subject {
        Some(subject) if judge => Some(judge::steps_detailed(
            session,
            &crate::runs::dir(&loaded.rec),
            &loaded.rec.id,
            graph,
            subject,
            &loaded.records,
        )?),
        _ => None,
    };
    let judged = judged.as_deref();
    let answer = status::shaped(session, loaded, judged, false);
    let drift = super::drift::judge(&session.ws.root, loaded);
    let ended = status::ended(session, loaded, judged, &drift);
    let current = graph.current();
    let rows: Vec<&Row> = answer.rows.iter().collect();
    let steps: Vec<_> = (graph.steps.iter().enumerate())
        .map(|(i, s)| {
            let gates = judged.and_then(|g| g.get(i)).map(Vec::as_slice);
            let mut step = step::of(graph, s, current == Some(i), gates);
            if let Some(row) = rows.get(i) {
                step::flagged(&mut step, row);
            }
            step::receipts(&mut step, &session.ws.root, &loaded.rec.id);
            step
        })
        .collect();
    Ok(Plan {
        templates: roots(graph),
        word: ended.word.to_owned(),
        judged: judged.is_some(),
        counts: Counts {
            passed: ended.passed,
            attested: ended.attested,
            waived: ended.waived,
            skipped: ended.skipped,
            stale: steps.iter().filter(|s| s.stale).count(),
        },
        steps,
        notes: answer.notes,
        invalid: graph.invalid.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::{Graph, Shape, Workspace, unplanned};

    #[test]
    fn a_plan_that_is_no_single_order_draws_no_step() -> Result<(), String> {
        let dir = writfold_runtime::testdir::Dir::new("plan-view").map_err(|e| e.to_string())?;
        std::fs::create_dir_all(dir.join("inventory/assets")).map_err(|e| e.to_string())?;
        let ws: Workspace =
            crate::workspace::discover(Some(&dir), &dir).map_err(|e| e.to_string())?;
        let graph = Graph {
            obstruction: Some("two orders".into()),
            ..Graph::default()
        };
        let why = "two orders".into();
        assert_eq!(
            unplanned(&graph, &ws, None),
            Some(Shape::Unreadable { why })
        );
        Ok(())
    }
}
