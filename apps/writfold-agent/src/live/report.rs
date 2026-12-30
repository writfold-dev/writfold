//! `/status` (#850): what the host holds for it. What does
//! not change in a session is read once, on the worker's thread; the rest is
//! read when the operator asks. Nothing here spends a request.
use crate::{
    auth::Source,
    core_policy::CorePolicy,
    instructions,
    present::Present,
    providers::models,
    session::{self, Where},
    tools::CoreTools,
};
use std::path::{Path, PathBuf};
use writfold_harness::event::ModelChoice;
use writfold_harness_view::{
    declared::Declared,
    report::{self, Stands},
    scene::Scene,
};

/// What contains a command here, in a few words; a result says the whole.
fn sandbox() -> String {
    if !crate::tools::run::sandbox::available() {
        return "not available here: a command runs only outside it, and asks".to_owned();
    }
    match writfold_runtime::contain::seccomp::denied() {
        Some(count) => format!("bubblewrap · a filter on {count} system calls"),
        None => "bubblewrap · no system-call filter on this architecture".to_owned(),
    }
}

/// What does not change in a session.
pub struct Facts {
    pub stands: Stands,
    pub declared: Declared,
    /// The KB as the model's `kb` tool reads it, for `/kb`.
    pub kb: crate::tools::Kb,
    /// What `report` may do here, as read at this start (#892).
    pub reports: super::reports::Rules,
    /// The session's tool roots, for the question at the first start.
    pub roots: crate::roots::Shared,
}

/// The facts of a session that has just started.
pub(super) fn facts(
    at: &Where,
    policy: &CorePolicy,
    set: &CoreTools,
    (found, resumed): (&instructions::Found, bool),
) -> Result<Facts, String> {
    // Read at start as the engine was given them. No default stands in for
    // what cannot be read: it would be looser than the operator's file.
    let standings = session::standings(at).map_err(|why| why.to_string())?;
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let reports = match &at.settings {
        Some(loaded) => super::reports::Rules {
            standing: standings.report,
            said: loaded.reports.clone(),
        },
        None => super::reports::Rules::read(standings.report, home.as_deref())?,
    };
    let pin = policy.pin_digest();
    let (requests, from) = session::turn(at);
    let requests = requests.unwrap_or(writfold_harness::engine::ROOT_FUEL);
    let stands = Stands {
        session: at.session.clone(),
        resumed,
        turn: format!("{requests} model requests, children's included · {from}"),
        run: at.run.clone(),
        kb: instructions::shown(&at.kb, home.as_deref()),
        pin: pin.map(|pin| pin.trim_start_matches("sha256:").chars().take(7).collect()),
        rules: writfold_kb::guard::rules::all(&at.kb, &at.cwd).0.len(),
        modes: policy.modes().len(),
        sandbox: sandbox(),
        roots: set.run.roots.now().bind.len(),
        shown: Vec::new(),
        files: (found.told.files.iter())
            .map(|file| file.name.clone())
            .collect(),
        standings,
        ..Stands::default()
    };
    Ok(Facts {
        roots: set.run.roots.clone(),
        stands,
        declared: policy.declared(),
        kb: set.kb.clone(),
        reports,
    })
}

/// The open step of the run's plan and how many there are; none for a run
/// without a plan, with every step closed, or that cannot be read.
fn step(at: &Where) -> Option<(usize, usize)> {
    let ws = writfold_kb::workspace::discover(Some(&at.kb), &at.cwd).ok()?;
    let tool = match &ws.repo {
        Some(_) => Some(writfold_kb::workspace::GitTool::locate().ok()?),
        None => None,
    };
    let now = writfold_kb::time::now();
    let session = writfold_kb::session::Session::open(&ws, tool.as_ref(), false, now).ok()?;
    let loaded = writfold_kb::plan::loaded(&session, &at.run, Path::new(&at.cwd)).ok()?;
    let open = loaded.graph.current()?;
    Some((open.saturating_add(1), loaded.graph.steps.len()))
}

/// `gpt-small (low, medium)`, for each model the operator's lists allow a
/// child besides the session's.
fn children(at: &Where, model: &ModelChoice) -> Vec<String> {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let projects = crate::child_models::projects(at);
    let (told, _) = crate::child_models::told(home.as_deref(), &projects, model.clone());
    let offered = told.offered(model).into_iter();
    offered
        .map(|(id, efforts, _)| format!("{id} ({efforts})"))
        .collect()
}

/// What holds the session now, for `/status`: read from the ledger and the
/// journal, and nothing is written.
fn held(at: &Where) -> Vec<String> {
    let Ok(ws) = writfold_kb::workspace::discover(Some(&at.kb), &at.cwd) else {
        return Vec::new();
    };
    let Some(repo) = ws.repo.as_ref() else {
        return Vec::new();
    };
    let journal = crate::journal::path(&repo.git_dir, &at.session);
    let read = crate::journal::read(&journal)
        .ok()
        .flatten()
        .unwrap_or_default();
    let now = crate::attempts::standing(&ws, &at.session, &read);
    match now.may_continue() {
        true => Vec::new(),
        false => now
            .held
            .iter()
            .map(crate::attempts::Held::happened)
            .collect(),
    }
}

/// `/status`.
pub(super) fn status(
    scene: &mut Scene,
    (present, source): (&mut Present, &Source),
    (at, facts): (&Where, &Facts),
) {
    let line = source.status();
    let signed_in = line
        .split_once(": ")
        .map_or(line.as_str(), |(_, said)| said);
    let signed_in = signed_in
        .strip_prefix("signed in with ")
        .unwrap_or(signed_in);
    let model = (scene.model.as_ref()).unwrap_or(&present.models.used);
    let effort_from = present.effort_from(model).map(str::to_owned);
    // Read now: a box may have added folders since the start.
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let bound = facts.roots.now().bind;
    let stands = Stands {
        roots: bound.len(),
        shown: bound
            .iter()
            .map(|f| crate::roots::shown(f, &home))
            .collect(),
        signed_in: signed_in.to_owned(),
        known: models::known(&model.id),
        model: Some(model.clone()),
        effort_from,
        own: present.reported.of(&model.id),
        step: step(at),
        children: children(at, model),
        held: held(at),
        ..facts.stands.clone()
    };
    let (title, mut facts) = report::status(scene, &stands);
    if present.forgotten > 0 {
        let late = format!("{} frames waited for the slow look", present.forgotten);
        facts.push(report::fact("screen", late));
    }
    scene.report(title, facts);
    present
        .clock
        .mark(writfold_harness_view::clock::Cause::Input);
}

/// `/tools`: print each model-visible tool's operations straight from the table (#1742).
pub(super) fn tools(scene: &mut Scene, present: &mut Present) {
    scene.report("/tools", crate::definitions::report_facts());
    present
        .clock
        .mark(writfold_harness_view::clock::Cause::Input);
}
