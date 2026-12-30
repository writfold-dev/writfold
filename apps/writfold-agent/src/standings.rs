//! The standing of each effect for a session (#550, #1354, #1677): the
//! defaults, the operator's own `harness.toml` (under `$XDG_CONFIG_HOME/writfold`
//! when set and absolute, else `~/.config/writfold`), and the project's
//! `.writfold/harness.toml`, read once via [`Settings::load`].
mod apply;
mod modes;
mod settings;
pub(crate) use apply::apply;
pub use modes::ModeFiles;
pub use settings::Settings;
pub(crate) use settings::models_in;

use crate::roots::{Declared, own_harness_file, parse, state_dir};
use std::path::{Path, PathBuf};
use writfold_core::native::approval::Standing;
#[cfg(test)]
use writfold_harness::event::ModelChoice;
use writfold_harness::standings::{Rules, Standings, Words};
use writfold_kb::deliver::config::Deny;

/// What a session starts from: no file has said a word, so the mode and the
/// built-in standings answer.
pub fn defaults() -> Standings {
    Standings {
        operator: Words::default(),
        project: Words::default(),
        report: Standing::Ask,
        web_operator: Vec::new(),
        web_project: None,
        servers: Vec::new(),
        never_outside: Vec::new(),
        modes: Default::default(),
        ask_wait_s: None,
        rules: Rules::default(),
    }
}

fn read(file: &Path) -> Result<Option<Declared>, String> {
    crate::roots::file_text(file)?
        .map(|text| parse(&text).map_err(|why| format!("{}: {why}", file.display())))
        .transpose()
}

/// The MCP servers the operator's own file names (#469).
pub fn servers(home: Option<&Path>) -> Vec<crate::mcp::Server> {
    let Some(home) = home else {
        return Vec::new();
    };
    match read(&own_harness_file(home)) {
        Ok(Some(declared)) => declared.mcp,
        _ => Vec::new(),
    }
}

fn mine(home: Option<&Path>) -> Declared {
    let file = home.map(|home| read(&own_harness_file(home)));
    match file {
        Some(Ok(Some(declared))) => declared,
        _ => Declared::default(),
    }
}

pub fn loads_instructions(home: Option<&Path>) -> bool {
    let file = home.map(|home| read(&own_harness_file(home)));
    match file {
        Some(Err(_)) => false,
        Some(Ok(Some(declared))) => declared.instructions.is_none_or(|(load, _)| load),
        _ => true,
    }
}

pub fn records(home: Option<&Path>, project: &[PathBuf]) -> bool {
    !any_off(home, project, |said| said.record.is_some_and(|(on, _)| !on))
}

pub fn asks(home: Option<&Path>, project: &[PathBuf]) -> bool {
    !any_off(home, project, |said| said.ask.is_some_and(|(on, _)| !on))
}

fn any_off(home: Option<&Path>, project: &[PathBuf], off: fn(&Declared) -> bool) -> bool {
    let mine = home.map(own_harness_file);
    (mine.iter().chain(project)).any(|file| match read(file) {
        Ok(said) => said.as_ref().is_some_and(off),
        Err(_) => true,
    })
}

pub fn turn(home: Option<&Path>, project: &[PathBuf]) -> (Option<u64>, &'static str) {
    let own = mine(home).turn.map(|(count, _)| count);
    let mut said = match own {
        Some(count) => (Some(count), crate::roots::HARNESS_FILE),
        None => (None, "the default"),
    };
    for file in project {
        let lower = read(file).ok().flatten().and_then(|declared| declared.turn);
        if let Some((count, _)) = lower
            && count < said.0.unwrap_or(writfold_harness::engine::ROOT_FUEL)
        {
            said = (Some(count), "the project's harness.toml");
        }
    }
    said
}

pub fn compact_at(home: Option<&Path>) -> Option<crate::roots::At> {
    mine(home).compact.map(|(at, _)| at)
}

pub fn screen(home: Option<&Path>) -> crate::roots::Screen {
    let set = mine(home).screen.map(|(set, _)| set).unwrap_or_default();
    set.with(|name| std::env::var(name).ok())
}

#[cfg(test)]
pub fn model(home: Option<&Path>, asked: Option<String>) -> (ModelChoice, Vec<String>) {
    use crate::providers::short;
    let set = mine(home).model.map(|(set, _)| set).unwrap_or_default();
    let (asked, named) = (asked.map(|id| short(&id)), set.id.map(|id| short(&id)));
    let id = (asked.or(named)).unwrap_or_else(|| crate::provider::DEFAULT_MODEL.to_owned());
    let ids = set.ids.iter().map(|id| short(id)).collect();
    (ModelChoice { id, effort: None }, ids)
}

pub fn declared_model(home: Option<&Path>) -> (Option<String>, Option<String>) {
    let set = mine(home).model.map(|(set, _)| set).unwrap_or_default();
    (set.id.map(|id| crate::providers::short(&id)), set.effort)
}

pub fn goal(home: Option<&Path>) -> crate::roots::GoalConfig {
    mine(home).goal.map(|(cfg, _)| cfg).unwrap_or_default()
}

pub fn tasks(
    home: Option<&Path>,
    project: &[PathBuf],
    sitting: writfold_core::native::task::Sitting,
) -> writfold_harness::event::TaskConfig {
    let op = mine(home).tasks;
    let proj: Vec<crate::roots::TasksDeclared> = project
        .iter()
        .filter_map(|file| read(file).ok().flatten().and_then(|d| d.tasks))
        .collect();
    crate::roots::tasks_cfg::resolve(op, &proj, sitting)
}

pub fn reports(home: Option<&Path>) -> Result<Reports, String> {
    let mut reports = Reports::default();
    let Some(home) = home else {
        return Ok(reports);
    };
    let folder = state_dir(home);
    let file = folder.join(crate::roots::HARNESS_FILE);
    let Some((set, line)) = read(&file)?.and_then(|declared| declared.reports) else {
        return Ok(reports);
    };
    if let Some(name) = set.deny {
        reports.deny = writfold_kb::report::deny_list(&folder.join(&name))
            .map_err(|why| format!("{}: line {line}: {why}", file.display()))?;
    }
    if let Some(to) = set.to {
        reports.to = to;
    }
    Ok(reports)
}

/// The deny list and the tracker of reports.
#[derive(Clone, Debug)]
pub struct Reports {
    pub deny: Deny,
    pub to: String,
}

impl Default for Reports {
    fn default() -> Self {
        Reports {
            deny: Deny {
                audience: "report".to_owned(),
                path: None,
                rules: Vec::new(),
            },
            to: writfold_kb::report::TRACKER.to_owned(),
        }
    }
}

/// The session's standings. An error names the file and the line, and the
/// session does not start.
#[cfg(test)]
pub fn for_session(files: &[PathBuf], home: Option<&Path>) -> Result<Standings, String> {
    for_session_in(files, home, Path::new("/"))
}

/// [`for_session`] scoped to `work_tree` (so `[[hold]]` with `in = "..."`
/// matches the session's canonical work tree).
#[cfg(test)]
pub fn for_session_in(
    files: &[PathBuf],
    home: Option<&Path>,
    work_tree: &Path,
) -> Result<Standings, String> {
    let mut standings = defaults();
    reports(home)?;
    if let Some(home) = home {
        let mine = own_harness_file(home);
        if let Some(declared) = read(&mine)? {
            apply(
                &mut standings,
                &declared,
                (&mine, true),
                (work_tree, Some(home)),
            )?;
        }
    }
    for file in files {
        if let Some(declared) = read(file)? {
            apply(&mut standings, &declared, (file, false), (work_tree, home))?;
        }
    }
    Ok(standings)
}

#[cfg(test)]
mod tests;
