//! `/status` and `/usage` (#850): what the host holds for them. What does
//! not change in a session is read once, on the worker's thread; the rest is
//! read when the operator asks. Nothing here spends a request.
use crate::{
    auth::{Source, USAGE},
    core_policy::CorePolicy,
    instructions,
    present::Present,
    provider::{models, plan},
    session::{self, Where},
    tools::CoreTools,
};
use std::path::{Path, PathBuf};
use writfold_harness_view::{
    declared::Declared,
    report::{self, Meter, Plan, Stands},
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
}

/// The facts of a session that has just started.
pub(super) fn facts(
    at: &Where,
    policy: &CorePolicy,
    set: &CoreTools,
    (found, resumed): (&instructions::Found, bool),
) -> Facts {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let pin = policy.pin_digest();
    let stands = Stands {
        session: at.session.clone(),
        resumed,
        run: at.run.clone(),
        kb: instructions::shown(&at.kb, home.as_deref()),
        pin: pin.map(|pin| pin.trim_start_matches("sha256:").chars().take(7).collect()),
        rules: writfold_kb::guard::rules::all(&at.kb, &at.cwd).0.len(),
        modes: policy.modes().len(),
        sandbox: sandbox(),
        roots: set.run.roots.bind.len(),
        files: (found.told.files.iter())
            .map(|file| file.name.clone())
            .collect(),
        // Read at start as the engine was given them.
        standings: session::standings(at).unwrap_or_default(),
        ..Stands::default()
    };
    Facts {
        stands,
        declared: policy.declared(),
        kb: set.kb.clone(),
    }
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

/// `/status`.
pub(super) fn status(
    scene: &mut Scene,
    (present, source): (&Present, &Source),
    (at, stands): (&Where, &Stands),
) {
    let line = source.status();
    let signed_in = line
        .split_once(": ")
        .map_or(line.as_str(), |(_, said)| said);
    let signed_in = signed_in
        .strip_prefix("signed in with ")
        .unwrap_or(signed_in);
    let model = (scene.model.as_ref()).unwrap_or(&present.models.used);
    let stands = Stands {
        signed_in: signed_in.to_owned(),
        known: models::known(&model.id),
        model: Some(model.clone()),
        step: step(at),
        ..stands.clone()
    };
    let (title, facts) = report::status(scene, &stands);
    scene.report(title, facts);
}

/// `/usage`.
pub(super) fn usage(scene: &mut Scene, present: &Present) {
    let model = (scene.model.as_ref()).unwrap_or(&present.models.used);
    let meter = Meter {
        window: models::window(&model.id),
        cut_at: present.cut_at,
        plan: present.on_plan().then(|| Plan {
            page: USAGE.to_owned(),
            refused: refused(scene),
        }),
    };
    let (title, facts) = report::usage(scene, &meter);
    scene.report(title, facts);
}

/// The last request refused for the plan's limit, in the words it failed
/// with.
fn refused(scene: &Scene) -> Option<(String, u64, String)> {
    let (agent, request, words) =
        (scene.failed.iter()).rfind(|(_, _, reason)| plan::over_limit(reason))?;
    let row = scene.agents.iter().find(|row| row.agent == *agent)?;
    Some((row.name.clone(), *request, words.clone()))
}

#[cfg(test)]
mod tests;
