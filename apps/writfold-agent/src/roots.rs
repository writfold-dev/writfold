//! Tool roots (#548): toolchains installed under the home folder, which
//! the sandbox hides, declared as read-only roots and accepted once.
//!
//! `.writfold/harness.toml` (under the policy pin) may say
//! `[run] tools = ["~/.cargo/bin", ...]` and `env = ["CARGO_HOME", ...]`.
//! Each root is bound read-only at its own path, `PATH` gains each root
//! that is or holds a `bin`, and the named variables pass through. A list
//! from a repository widens what a contained command can read, so it binds
//! nothing until the operator has accepted those exact bytes (the digest
//! of the list is the key, kept in the operator's own state, never in a
//! repository). The operator's own `~/.config/writfold/harness.toml`
//! needs no acceptance and is never read from a repository. A root that is
//! the home folder, the file system's root or contains the work tree is
//! refused; credential files inside a root read as empty; a root too big
//! to check for them is refused, never half checked.
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use writfold_runtime::contain::holds_home;

mod at;
mod children;
pub mod edit;
pub mod goal_cfg;
mod kept;
mod links;
pub mod modes;
mod offer;
pub mod own;
pub mod programs;
mod reports;
mod screen;
pub mod signin;
mod text;
pub use at::At;
pub use goal_cfg::GoalConfig;
use kept::state_dir;
pub use kept::{accept, accepted};
pub use offer::{
    First, Machine, Met, Shared, is_browsers, is_registry, named_library, only_the_registry,
    point_browsers, shown, wanted,
};
pub use reports::Tracker;
pub use screen::Screen;
pub(crate) use text::file_text;

/// Credential files that read as empty inside any root.
pub const MASKED: [&str; 4] = ["credentials.toml", ".npmrc", ".netrc", "auth.json"];
/// How many directory entries a root may hold before it is refused: the
/// check for credential files must see them all.
const WALK_LIMIT: usize = 50_000;
const SCHEMA: &str = "writfold-harness/1";

/// What a harness file declares for `run`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Declared {
    pub tools: Vec<String>,
    pub env: Vec<String>,
    /// `[run] signin` (#981): more places that may hold a sign-in, and the
    /// line. Only the operator's own file may say it.
    pub signin: Option<(Vec<String>, usize)>,
    /// `[effects]`: an effect's name, the standing it names and its line
    /// (#550). Not part of what an acceptance names: a file can only
    /// narrow here, or the operator's own file sets it.
    pub effects: Vec<(String, String, usize)>,
    /// `[outside] never`: commands that never run outside the sandbox.
    pub never: Vec<String>,
    /// `[ask] wait_s`: seconds a request waits for the operator, and its line.
    pub ask_wait: Option<(u64, usize)>,
    /// `[mcp.NAME]`: the servers the host may start to publish (#469). Only
    /// the operator's own file may name one.
    pub mcp: Vec<crate::mcp::Server>,
    /// `[web] allow`: the origins `web` may fetch, as the file wrote them,
    /// and the line (#677).
    pub web_allow: Option<(Vec<String>, usize)>,
    /// `[usage] record`: whether responses are added to the record of use,
    /// and the line (#883). A project file can only say `false`.
    pub record: Option<(bool, usize)>,
    /// `[usage] ask`: whether the Codex CLI is asked what is left on a
    /// plan, and the line (#1114). A project file can only say `false`.
    pub ask: Option<(bool, usize)>,
    /// `[instructions] load`: whether instruction files are given to the
    /// model, and the line (#846). Only the operator's own file may say it.
    pub instructions: Option<(bool, usize)>,
    /// `[model]`: the model of a new session, and the line (#848). Only
    /// the operator's own file may name one.
    pub model: Option<(ModelSetting, usize)>,
    /// `[model] children` (#975): the models a child may run on. A
    /// project's list can only remove.
    pub children: Option<Vec<writfold_harness::children::Listed>>,
    /// `[turn] requests`: the model requests a turn may spend, and the line
    /// (#1581). A project file can only lower it.
    pub turn: Option<(u64, usize)>,
    /// `[model] strict`, and its line. Only the operator's own file.
    pub strict: Option<(bool, usize)>,
    /// `[compact] at`: when a cut is due, and the line (#854). Only the
    /// operator's own file may say it.
    pub compact: Option<(At, usize)>,
    /// `[screen]`: how the terminal is used, and the line (#873, #874).
    /// Only the operator's own file may say it.
    pub screen: Option<(Screen, usize)>,
    /// `[mode]` and `[[mode.under]]` (#1297).
    pub mode: modes::ModeSaid,
    /// `[reports]` (#892): the deny list and the tracker, and the table's
    /// line. Only the operator's own file may say it.
    pub reports: Option<(Tracker, usize)>,
    /// `[goal]` (#1602): default request allowance and early-end stop bound.
    /// Only the operator's own file may say it.
    pub goal: Option<(GoalConfig, usize)>,
}

/// What `[model]` says.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ModelSetting {
    pub id: Option<String>,
    pub effort: Option<String>,
    /// More models `/model` lists.
    pub ids: Vec<String>,
}

impl Declared {
    /// What the file sets that only the operator's own may, and its line.
    pub fn operators_only(&self) -> Option<(&'static str, usize)> {
        let load = self
            .instructions
            .map(|(_, line)| ("`[instructions] load`", line));
        let model = self.model.as_ref().map(|(_, line)| ("`[model]`", *line));
        let compact = self.compact.map(|(_, line)| ("`[compact] at`", line));
        let screen = self.screen.map(|(_, line)| ("`[screen]`", line));
        let strict = self.strict.map(|(_, line)| ("`[model] strict`", line));
        let signin = (self.signin.as_ref()).map(|(_, line)| ("`[run] signin`", *line));
        let reports = (self.reports.as_ref()).map(|(_, line)| ("`[reports]`", *line));
        let goal = self.goal.map(|(_, line)| ("`[goal]`", line));
        (load.or(model).or(compact).or(screen).or(strict).or(signin))
            .or(reports)
            .or(goal)
            .or_else(|| self.mode.operators_only())
    }

    /// The table a `[name]` line opens.
    fn table(&mut self, name: &str, line: usize) -> Result<&'static str, String> {
        const TABLES: [&str; 14] = [
            "mode",
            "run",
            "effects",
            "outside",
            "ask",
            "web",
            "instructions",
            "model",
            "compact",
            "screen",
            "usage",
            "reports",
            "turn",
            "goal",
        ];
        // `[[mode.under]]`, its outer brackets already taken off.
        if name == "[mode.under]" {
            return Ok(self.mode.another(line));
        }
        if let Some(server) = name.strip_prefix("mcp.") {
            self.mcp.push(crate::mcp::Server::named(server, line));
            return Ok("mcp");
        }
        self.reports_header(name, line);
        let known = TABLES.into_iter().find(|table| *table == name);
        known.ok_or_else(|| format!("`[{name}]` is not a table of this file"))
    }

    /// `[turn] requests` (#1581): below twenty a turn could not report.
    fn requests(&mut self, value: &str, line: usize) -> Result<(), String> {
        let count = value.parse::<u64>().ok().filter(|count| *count >= 20);
        let count = count.ok_or("`requests` is a whole number of at least 20")?;
        self.turn = Some((count, line));
        Ok(())
    }

    /// A true-or-false key: `[usage] record` (#883) and `ask` (#1114), and
    /// `[instructions] load` (#846).
    fn switch(&mut self, key: &str, value: &str, line: usize) -> Result<(), String> {
        let on = value
            .parse::<bool>()
            .map_err(|why| format!("`{key}` is true or false: {why}"))?;
        let set = match key {
            "ask" => &mut self.ask,
            "load" => &mut self.instructions,
            _ => &mut self.record,
        };
        *set = Some((on, line));
        Ok(())
    }

    /// One line of `[model]`.
    fn model<'a>(
        &mut self,
        key: &str,
        value: &str,
        line: usize,
        more: &mut impl Iterator<Item = (usize, &'a str)>,
    ) -> Result<(), String> {
        if key == "children" {
            let list = children::gather(value, more)?;
            self.children = Some(children::read(&list)?);
            return Ok(());
        }
        if key == "strict" {
            let on = value
                .parse::<bool>()
                .map_err(|why| format!("`strict` is true or false: {why}"))?;
            self.strict = Some((on, line));
            return Ok(());
        }
        let (model, _) = self.model.get_or_insert((ModelSetting::default(), line));
        let one = || match strings(&format!("[{value}]"))?.as_slice() {
            [word] if !word.contains(char::is_whitespace) => Ok(Some(word.clone())),
            _ => Err(format!("`{key}` is one word: {key} = \"…\"")),
        };
        match key {
            "id" => model.id = one()?,
            "effort" => model.effort = one()?,
            "ids" => model.ids = strings(value)?,
            _ => return Err(format!("`{key}` is not a key of `[model]`")),
        }
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.tools.is_empty() && self.env.is_empty()
    }

    /// The list's digest: what an acceptance names.
    pub fn digest(&self) -> String {
        let mut hash = Sha256::new();
        for (name, items) in [("tools", &self.tools), ("env", &self.env)] {
            hash.update(name.as_bytes());
            for item in items {
                hash.update([0]);
                hash.update(item.as_bytes());
            }
            hash.update([1]);
        }
        hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }
}

fn strings(text: &str) -> Result<Vec<String>, String> {
    let inner = text
        .trim()
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .ok_or("a list is written on one line: [\"a\", \"b\"]")?;
    let mut out = Vec::new();
    for item in inner.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let word = item
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .filter(|word| !word.is_empty() && !word.contains(['"', '\\', '\0']))
            .ok_or_else(|| format!("{item}: a plain quoted string"))?;
        out.push(word.to_owned());
    }
    Ok(out)
}

/// Read a harness file: `[run]` (tool roots), `[effects]` (a standing per
/// effect), `[outside]` (`never`, commands that never run outside) and
/// `[ask]` (`wait_s`).
/// Anything it does not understand is an error: a file that widens the
/// sandbox is not guessed at.
pub fn parse(text: &str) -> Result<Declared, String> {
    let (mut declared, mut table, mut schema) = (Declared::default(), "", false);
    let mut lines = text.lines().enumerate();
    while let Some((n, raw)) = lines.next() {
        let line = raw.trim();
        let at = |why: &str| format!("line {}: {why}", n + 1);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            table = declared.table(name, n + 1).map_err(|why| at(&why))?;
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(at("expected `key = value` or a table such as `[run]`"));
        };
        let (key, value) = (key.trim(), value.trim());
        match (table, key) {
            ("", "schema") if value == format!("\"{SCHEMA}\"") => schema = true,
            ("run", "tools") => declared.tools = strings(value).map_err(|why| at(&why))?,
            ("run", "env") => declared.env = strings(value).map_err(|why| at(&why))?,
            ("run", "signin") => {
                declared.signin = Some((strings(value).map_err(|why| at(&why))?, n + 1));
            }
            ("effects", name) => {
                let word = value
                    .strip_prefix('"')
                    .and_then(|rest| rest.strip_suffix('"'))
                    .filter(|word| ["held", "ask", "off"].contains(word))
                    .ok_or_else(|| at("a standing is \"held\", \"ask\" or \"off\""))?;
                declared
                    .effects
                    .push((name.to_owned(), word.to_owned(), n + 1));
            }
            ("turn", "requests") => (declared.requests(value, n + 1)).map_err(|why| at(&why))?,
            ("ask", "wait_s") => {
                let seconds = value
                    .parse::<u64>()
                    .map_err(|why| at(&format!("`wait_s` is a whole number of seconds: {why}")))?;
                declared.ask_wait = Some((seconds, n + 1));
            }
            ("mcp", "command") | ("mcp", "env") => {
                let items = strings(value).map_err(|why| at(&why))?;
                let Some(server) = declared.mcp.last_mut() else {
                    return Err(at("no `[mcp.NAME]` above"));
                };
                server.set(key, items);
            }
            ("web", "allow") => {
                declared.web_allow = Some((strings(value).map_err(|why| at(&why))?, n + 1));
            }
            ("model", key) => declared
                .model(key, value, n + 1, &mut lines)
                .map_err(|why| at(&why))?,
            ("screen", key) => {
                let (screen, _) = declared.screen.get_or_insert((Screen::default(), n + 1));
                screen.set(key, value).map_err(|why| at(&why))?;
            }
            ("compact", "at") => {
                declared.compact = Some((At::read(value).map_err(|why| at(&why))?, n + 1));
            }
            ("usage", "record" | "ask") | ("instructions", "load") => {
                (declared.switch(key, value, n + 1)).map_err(|why| at(&why))?
            }
            ("reports", key) => (declared.reports(key, value, n + 1)).map_err(|why| at(&why))?,
            ("mode" | "mode.under", key) => {
                (declared.mode.said(table, (key, value), n + 1)).map_err(|why| at(&why))?;
            }
            ("outside", "never") => declared.never = strings(value).map_err(|why| at(&why))?,
            ("goal", key) => GoalConfig::set_slot(&mut declared.goal, key, value, n + 1)
                .map_err(|why| at(&why))?,
            _ => return Err(at(&format!("`{key}` is not read here"))),
        }
    }
    let none = || format!("the file says no schema = \"{SCHEMA}\"");
    schema.then_some(declared).ok_or_else(none)
}

/// A root as named: `~/` is the home folder, otherwise absolute.
fn expand(named: &str, home: &Path) -> Result<PathBuf, String> {
    let path = match named.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(named),
    };
    if path.is_absolute()
        && !path
            .components()
            .any(|c| c == std::path::Component::ParentDir)
    {
        Ok(path)
    } else {
        Err(format!(
            "{named}: a root is absolute (or `~/…`) with no `..`"
        ))
    }
}

/// Every credential file under `root`, or an error when `root` has more
/// entries than can be checked.
fn credentials(root: &Path) -> Result<Vec<PathBuf>, String> {
    let (mut found, mut seen, mut stack) = (Vec::new(), 0_usize, vec![root.to_path_buf()]);
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > WALK_LIMIT {
                return Err(format!(
                    "{}: too many entries to check for credential files; name a smaller root",
                    root.display()
                ));
            }
            let path = entry.path();
            let kind = entry.file_type();
            if kind.as_ref().is_ok_and(std::fs::FileType::is_dir) {
                stack.push(path);
            } else if path
                .file_name()
                .is_some_and(|name| MASKED.iter().any(|m| name == *m))
            {
                found.push(path);
            }
        }
    }
    Ok(found)
}

/// The sandbox's tool roots, as the session resolved them.
#[derive(Clone, Debug, Default)]
pub struct Roots {
    /// Bound read-only at their own path.
    pub bind: Vec<PathBuf>,
    /// Credential files inside them, bound over by an empty file.
    pub masked: Vec<PathBuf>,
    /// Each library link among them, and the file it led to at its yes.
    pub led: Vec<(PathBuf, PathBuf)>,
    /// Roots that are or hold a `bin`, as they were added. The sandbox's
    /// `PATH` has them in the operator's order.
    pub path: Vec<PathBuf>,
    /// Variables that pass through, with the values this process has.
    pub env: Vec<(String, String)>,
    /// The operator's additions to the places that may hold a sign-in.
    pub signin: Vec<PathBuf>,
    /// A declared list that was not accepted: its digest. Nothing from it
    /// is bound.
    pub waiting: Option<String>,
    /// Why the declared roots could not be used: nothing is bound.
    pub problem: Option<String>,
}

impl Roots {
    /// Resolve `declared` for a session in `tree`: refuse a root that is
    /// the home folder, the file system's root or contains the tree; skip
    /// one that does not exist on this machine.
    pub fn resolve(declared: &Declared, home: &Path, tree: &Path) -> Result<Roots, String> {
        let mut roots = Roots::default();
        for named in &declared.tools {
            let path = expand(named, home)?;
            let Ok(real) = std::fs::canonicalize(&path) else {
                continue;
            };
            if holds_home(&real, Some(home)) || tree.starts_with(&real) {
                return Err(format!(
                    "{named}: a root is never the home folder, the file system's root or a folder that holds the work tree"
                ));
            }
            roots.masked.extend(credentials(&real)?);
            if real.file_name().is_some_and(|name| name == "bin") || real.join("bin").is_dir() {
                roots.path.push(if real.join("bin").is_dir() {
                    real.join("bin")
                } else {
                    real.clone()
                });
            }
            roots.bind.push(real);
        }
        for name in &declared.env {
            if let Ok(value) = std::env::var(name) {
                roots.env.push((name.clone(), value));
            }
        }
        for folder in roots.bind.clone() {
            point_browsers(&mut roots, &folder);
        }
        Ok(roots)
    }
}

/// The roots a session in `tree` binds: the operator's own file, then the
/// project's list when it was accepted. A list that cannot be read or
/// resolved binds nothing and says why (`problem`).
pub fn for_session(files: &[PathBuf], tree: &Path, home: &Path) -> Roots {
    gather(files, tree, home).unwrap_or_else(|why| Roots {
        problem: Some(why),
        ..Roots::default()
    })
}

fn gather(files: &[PathBuf], tree: &Path, home: &Path) -> Result<Roots, String> {
    let mine = state_dir(home).join("harness.toml");
    let mut bound = Roots::default();
    let mut lists = Vec::new();
    let read = |file: &Path| -> Result<Option<Declared>, String> {
        file_text(file)?
            .map(|text| parse(&text).map_err(|why| format!("{}: {why}", file.display())))
            .transpose()
    };
    lists.extend(read(&mine)?.map(|declared| (declared, true)));
    let added = lists.iter().filter_map(|(mine, _)| mine.signin.as_ref());
    for named in added.flat_map(|(named, _)| named) {
        bound.signin.push(expand(named, home)?);
    }
    for file in files {
        lists.extend(read(file)?.map(|declared| (declared, false)));
    }
    for (declared, own) in lists.iter().filter(|(d, _)| !d.is_empty()) {
        if !*own && !accepted(home, &declared.digest()) {
            bound.waiting = Some(declared.digest());
            continue;
        }
        let more = Roots::resolve(declared, home, tree)?;
        bound.bind.extend(more.bind);
        bound.masked.extend(more.masked);
        bound.path.extend(more.path);
        bound.env.extend(more.env);
    }
    Ok(bound)
}

pub mod accept;

#[cfg(test)]
mod tests;
