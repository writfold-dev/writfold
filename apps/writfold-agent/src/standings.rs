//! The standing of each effect for a session (#550): the defaults, the
//! operator's own `~/.config/writfold/harness.toml`, and the project's
//! `.writfold/harness.toml`, which is under the policy pin.
//!
//! The project's file can only narrow: it may set an effect to `ask` or
//! `off`, and a file that says `held` is refused at session start, naming
//! its line. The effective standing is the stricter of the two, by Core's
//! proved `approval::effective`. The operator's file may hold the network
//! or publishing; neither file can hold `outside`.
mod modes;
pub use modes::{ModeFiles, modes};

use crate::roots::{Declared, parse};
use std::path::{Path, PathBuf};
use writfold_core::native::approval::{Standing, effective, project_ok};
use writfold_harness::event::ModelChoice;
use writfold_harness::standings::{DECLARED, Standings, Words};
use writfold_kb::deliver::config::Deny;

/// The effects a file may name.
const EFFECTS: [&str; 9] = [
    "read", "change", "network", "folders", "deliver", "publish", "commit", "web", "report",
];

fn standing_of(word: &str) -> Standing {
    match word {
        "held" => Standing::Held,
        "off" => Standing::Off,
        _ => Standing::Ask,
    }
}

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
    }
}

/// Keep what one file says of `name`. A second project file narrows the
/// first, and can only narrow.
fn keep(standings: &mut Standings, name: &str, (said, own): (Standing, bool)) {
    if name == "report" {
        standings.report = if own {
            said
        } else {
            effective(said, standings.report)
        };
        return;
    }
    let words = if own {
        &mut standings.operator
    } else {
        &mut standings.project
    };
    let reach = DECLARED.into_iter().find(|reach| reach.name() == name);
    if let Some(slot) = reach.and_then(|reach| words.slot(reach)) {
        *slot = Some(slot.map_or(said, |held| effective(said, held)));
    }
}

fn read(file: &Path) -> Result<Option<Declared>, String> {
    crate::roots::file_text(file)?
        .map(|text| parse(&text).map_err(|why| format!("{}: {why}", file.display())))
        .transpose()
}

/// The origins a `[web] allow` list names, each in its one spelling.
fn web_origins(list: &[String]) -> Result<Vec<String>, String> {
    list.iter()
        .map(|entry| {
            let bare = entry.trim_end_matches('/');
            let tail = bare.split_once("://").map_or("", |(_, rest)| rest);
            let plain = !tail.contains(['/', '?', '#']);
            match writfold_harness::web::origin_of(bare) {
                Some(origin) if plain => Ok(origin),
                _ => Err(format!(
                    "`{entry}` is not an origin: write https://host or https://host:port, nothing after it"
                )),
            }
        })
        .collect()
}

/// What only the operator's own file may say.
fn refused_of_a_project(declared: &Declared, file: &Path) -> Result<(), String> {
    if let Some((what, line)) = declared.operators_only() {
        return Err(format!(
            "{}: line {line}: a project file cannot set {what}: only the operator's own harness file may",
            file.display()
        ));
    }
    if let Some((true, line)) = declared.record {
        return Err(format!(
            "{}: line {line}: a project file can only narrow: `[usage] record = true` is refused (the record is on unless a file says `false`)",
            file.display()
        ));
    }
    if let Some((true, line)) = declared.ask {
        return Err(format!(
            "{}: line {line}: a project file can only narrow: `[usage] ask = true` is refused (Codex is asked unless a file says `false`)",
            file.display()
        ));
    }
    Ok(())
}

/// Apply one file's `[effects]`. `own` is the operator's file.
fn apply(
    standings: &mut Standings,
    declared: &Declared,
    (file, own): (&Path, bool),
) -> Result<(), String> {
    if let Some(server) = declared.mcp.first() {
        if !own {
            return Err(format!(
                "{}: line {}: a project file cannot name an MCP server (`[mcp.{}]`): only the operator's own harness file may, because the host would start its command",
                file.display(),
                server.line,
                server.name
            ));
        }
        standings.servers = declared
            .mcp
            .iter()
            .map(|s| writfold_harness::standings::Server {
                name: s.name.clone(),
                command: s.command.clone(),
            })
            .collect();
    }
    if !own {
        refused_of_a_project(declared, file)?;
    }
    if let Some((list, line)) = &declared.web_allow {
        let origins =
            web_origins(list).map_err(|why| format!("{}: line {line}: {why}", file.display()))?;
        if own {
            standings.web_operator = origins;
        } else {
            // A project can only remove an origin: its lists are met together.
            standings.web_project = Some(match standings.web_project.take() {
                None => origins,
                Some(held) => held.into_iter().filter(|o| origins.contains(o)).collect(),
            });
        }
    }
    if let Some((wait, line)) = declared.ask_wait {
        let problem = |why: &str| format!("{}: line {line}: {why}", file.display());
        if wait == 0 {
            return Err(problem(
                "`wait_s` is a number of seconds, at least 1; leave it out to wait",
            ));
        }
        // A project's wait can only be shorter than the operator's: a
        // request ends sooner, never later.
        standings.ask_wait_s = match (own, standings.ask_wait_s) {
            (false, Some(held)) => Some(held.min(wait)),
            _ => Some(wait),
        };
    }
    for (name, word, line) in &declared.effects {
        let said = standing_of(word);
        let problem = |why: &str| format!("{}: line {line}: {why}", file.display());
        if name != "outside" && !EFFECTS.contains(&name.as_str()) {
            return Err(problem(&format!("`{name}` is not an effect")));
        }
        if name == "read" {
            return Err(problem(
                "reading is always held; there is nothing to narrow",
            ));
        }
        if name == "outside" && said == Standing::Held {
            return Err(problem("`outside` is never held, in any file"));
        }
        if !own && !project_ok(said) {
            return Err(problem(&format!(
                "a project file can only narrow: `{name} = \"held\"` is refused (only the operator's own file may hold an effect)"
            )));
        }
        keep(standings, name, (said, own));
    }
    Ok(())
}

/// The MCP servers the operator's own file names (#469), with the
/// variables each is given. A file that does not parse names none here: the
/// session start has already refused it.
pub fn servers(home: Option<&Path>) -> Vec<crate::mcp::Server> {
    let Some(home) = home else {
        return Vec::new();
    };
    match read(&home.join(".config/writfold/harness.toml")) {
        Ok(Some(declared)) => declared.mcp,
        _ => Vec::new(),
    }
}

/// The operator's own file; empty when there is none, or when it does not
/// parse: the session start has already refused that.
fn mine(home: Option<&Path>) -> Declared {
    let file = home.map(|home| read(&home.join(".config/writfold/harness.toml")));
    match file {
        Some(Ok(Some(declared))) => declared,
        _ => Declared::default(),
    }
}

/// Whether the operator's own file leaves the instruction files on (#846):
/// they are, unless it says `[instructions] load = false`, or does not read.
pub fn loads_instructions(home: Option<&Path>) -> bool {
    let file = home.map(|home| read(&home.join(".config/writfold/harness.toml")));
    match file {
        Some(Err(_)) => false,
        _ => mine(home).instructions.is_none_or(|(load, _)| load),
    }
}

/// Whether responses are added to the record of use (#883): they are,
/// unless the operator's own file or a project's says `[usage] record =
/// false`.
pub fn records(home: Option<&Path>, project: &[PathBuf]) -> bool {
    !any_off(home, project, |said| said.record.is_some_and(|(on, _)| !on))
}

/// Whether the Codex CLI is asked what is left on a plan (#1114): it is,
/// unless the operator's own file or a project's says `[usage] ask = false`.
pub fn asks(home: Option<&Path>, project: &[PathBuf]) -> bool {
    !any_off(home, project, |said| said.ask.is_some_and(|(on, _)| !on))
}

/// Whether the operator's file or a project's says `off`, or does not read:
/// that is never taken as unset.
fn any_off(home: Option<&Path>, project: &[PathBuf], off: fn(&Declared) -> bool) -> bool {
    let mine = home.map(|home| home.join(".config/writfold/harness.toml"));
    (mine.iter().chain(project)).any(|file| match read(file) {
        Ok(said) => said.as_ref().is_some_and(off),
        Err(_) => true,
    })
}

/// The model requests a turn may spend where a file sets them (#1581), and
/// whose file: the operator's number, else the default, which a project's
/// file may only lower. A file that does not read sets nothing here: the
/// session's standings refuse the start.
pub fn turn(home: Option<&Path>, project: &[PathBuf]) -> (Option<u64>, &'static str) {
    let own = mine(home).turn.map(|(count, _)| count);
    let mut said = match own {
        Some(count) => (Some(count), "harness.toml"),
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

/// When the operator's own file says a cut of the context is due (#854).
pub fn compact_at(home: Option<&Path>) -> Option<crate::roots::At> {
    mine(home).compact.map(|(at, _)| at)
}

/// How the terminal is used: the operator's own file, and the environment
/// over it (#873).
pub fn screen(home: Option<&Path>) -> crate::roots::Screen {
    let set = mine(home).screen.map(|(set, _)| set).unwrap_or_default();
    set.with(|name| std::env::var(name).ok())
}

/// The model of a new session (#848), and the operator's own list for
/// `/model`: the one `asked` for on the command line, else the operator's
/// `[model]`, else the default. It has no effort here: that is
/// `efforts`' word, which also remembers.
pub fn model(home: Option<&Path>, asked: Option<String>) -> (ModelChoice, Vec<String>) {
    use crate::providers::short;
    let set = mine(home).model.map(|(set, _)| set).unwrap_or_default();
    let (asked, named) = (asked.map(|id| short(&id)), set.id.map(|id| short(&id)));
    let id = (asked.or(named)).unwrap_or_else(|| crate::provider::DEFAULT_MODEL.to_owned());
    let ids = set.ids.iter().map(|id| short(id)).collect();
    (ModelChoice { id, effort: None }, ids)
}

/// The `id` and the `effort` of the operator's `[model]`.
pub fn declared_model(home: Option<&Path>) -> (Option<String>, Option<String>) {
    let set = mine(home).model.map(|(set, _)| set).unwrap_or_default();
    (set.id.map(|id| crate::providers::short(&id)), set.effort)
}

/// What the operator's own file says of `[goal]` (#1602).
pub fn goal(home: Option<&Path>) -> crate::roots::GoalConfig {
    mine(home).goal.map(|(cfg, _)| cfg).unwrap_or_default()
}

/// Effective `[tasks]` configuration, combining operator and project files
/// through Core's proved `native::task::{lower, waking}` (#989).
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

/// What the operator's own file says of reports (#892). A list that cannot
/// be read or parsed is an error: nothing is posted past it unread.
pub fn reports(home: Option<&Path>) -> Result<Reports, String> {
    let mut reports = Reports::default();
    let Some(home) = home else {
        return Ok(reports);
    };
    let folder = home.join(".config/writfold");
    let file = folder.join("harness.toml");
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
pub fn for_session(files: &[PathBuf], home: Option<&Path>) -> Result<Standings, String> {
    let mut standings = defaults();
    // A list it names must read, or the session does not start.
    reports(home)?;
    if let Some(home) = home {
        let mine = home.join(".config/writfold/harness.toml");
        if let Some(declared) = read(&mine)? {
            apply(&mut standings, &declared, (&mine, true))?;
        }
    }
    for file in files {
        if let Some(declared) = read(file)? {
            apply(&mut standings, &declared, (file, false))?;
            standings.never_outside.extend(
                declared
                    .never
                    .iter()
                    .map(|command| command.split_whitespace().map(str::to_owned).collect()),
            );
        }
    }
    Ok(standings)
}

#[cfg(test)]
mod tests;
