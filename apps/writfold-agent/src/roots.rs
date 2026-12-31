//! Tool roots (#548) and the harness configuration reader (#1677, #1354):
//! toolchains installed under the home folder, which the sandbox hides,
//! declared as read-only roots and accepted once; and the single
//! `writfold_sources::defs` reader for `harness.toml`.
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use writfold_runtime::contain::holds_home;

mod at;
pub mod edit;
pub mod goal_cfg;
mod kept;
mod links;
pub mod modes;
mod offer;
pub mod own;
mod parse;
pub mod programs;
mod reports;
mod screen;
pub mod signin;
pub mod tasks_cfg;
mod text;
pub use at::At;
pub use goal_cfg::GoalConfig;
pub(crate) use kept::{
    HARNESS_FILE, operator_dir_here, other_operator_dir_here, own_harness_file, project_files,
    state_dir,
};
pub use kept::{accept, accepted};
pub use offer::{
    First, Machine, Met, Shared, git_db_has_secret, is_browsers, is_registry, named_library,
    only_the_registry, point_browsers, point_cargo, shown, wanted,
};
pub use parse::{ParsedScope, StatementBlock, parse};
pub use reports::Tracker;
pub use screen::Screen;
pub use tasks_cfg::TasksDeclared;
pub(crate) use text::file_text;

/// Credential files that read as empty inside any root.
pub const MASKED: [&str; 4] = ["credentials.toml", ".npmrc", ".netrc", "auth.json"];
/// How many directory entries a root may hold before it is refused: the
/// check for credential files must see them all.
const WALK_LIMIT: usize = 50_000;
const SCHEMA: &str = "writfold-harness/1";

/// What a harness file declares.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Declared {
    pub tools: Vec<String>,
    pub env: Vec<String>,
    /// `[run] signin` (#981): more places that may hold a sign-in, and the
    /// line. Only the operator's own file may say it.
    pub signin: Option<(Vec<String>, usize)>,
    /// Statement blocks (`[hold]`, `[ask]`, `[never]`, `[only]` and `[[...]]`)
    /// with line numbers and optional `in = "..."` tree paths (#1354, #1314).
    pub statements: Vec<StatementBlock>,
    /// `[ask] wait_s`: seconds a request waits for the operator, and its line.
    pub ask_wait: Option<(u64, usize)>,
    /// `[mcp.NAME]`: the servers the host may start to publish (#469). Only
    /// the operator's own file may name one.
    pub mcp: Vec<crate::mcp::Server>,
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
    pub goal: Option<(GoalConfig, usize)>,
    /// `[tasks]` (#989): background task switch (`on` operator-only) and limits.
    pub tasks: Option<TasksDeclared>,
    /// `[start] remember` (#952): whether interactive starts record work trees
    /// in the projects list. Operator-only.
    pub remember: Option<(bool, usize)>,
    /// `[update] mode` (#1381): `"auto"`, `"notify"`, or `"off"`. Operator-only.
    pub update: Option<(writfold_core::native::update::Mode, usize)>,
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
        let tasks = self
            .tasks
            .and_then(|t| t.on)
            .map(|(_, l)| ("`[tasks] on`", l));
        let remember = self.remember.map(|(_, l)| ("`[start] remember`", l));
        let update = self.update.map(|(_, l)| ("`[update]`", l));
        (load.or(model).or(compact).or(screen).or(strict).or(signin))
            .or(reports)
            .or(goal)
            .or(tasks)
            .or(remember)
            .or(update)
            .or_else(|| self.mode.operators_only())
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

/// A root or folder as named: `~/` is the home folder, otherwise absolute.
pub(crate) fn expand(named: &str, home: &Path) -> Result<PathBuf, String> {
    let path = match named.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None if named == "~" => home.to_path_buf(),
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
            if git_db_has_secret(&real) {
                return Err(format!(
                    "{named}: a cargo git/db repository holds a remote credential or unreadable config"
                ));
            }
            roots.masked.extend(credentials(&real)?);
            if !is_registry(&real)
                && (real.file_name().is_some_and(|name| name == "bin") || real.join("bin").is_dir())
            {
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
            point_cargo(&mut roots, &folder);
            point_browsers(&mut roots, &folder);
        }
        Ok(roots)
    }

    /// Resolve already-parsed operator and project declarations (no extra disk reads).
    pub fn from_declared(
        operator: Option<&Declared>,
        projects: &[&Declared],
        tree: &Path,
        home: &Path,
    ) -> Self {
        resolve_all(operator, projects, tree, home).unwrap_or_else(|why| Roots {
            problem: Some(why),
            ..Roots::default()
        })
    }
}

fn resolve_all(
    operator: Option<&Declared>,
    projects: &[&Declared],
    tree: &Path,
    home: &Path,
) -> Result<Roots, String> {
    let mut bound = Roots::default();
    if let Some(mine) = operator {
        if let Some((named, _)) = &mine.signin {
            for one in named {
                bound.signin.push(expand(one, home)?);
            }
        }
        if !mine.is_empty() {
            let more = Roots::resolve(mine, home, tree)?;
            bound.bind.extend(more.bind);
            bound.masked.extend(more.masked);
            bound.path.extend(more.path);
            bound.env.extend(more.env);
        }
    }
    for declared in projects.iter().copied().filter(|d| !d.is_empty()) {
        if !accepted(home, &declared.digest()) {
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
    let mine = own_harness_file(home);
    let read = |file: &Path| -> Result<Option<Declared>, String> {
        file_text(file)?
            .map(|text| parse(&text).map_err(|why| format!("{}: {why}", file.display())))
            .transpose()
    };
    let operator = read(&mine)?;
    let mut projects = Vec::new();
    for file in files {
        if let Some(declared) = read(file)? {
            projects.push(declared);
        }
    }
    let refs: Vec<&Declared> = projects.iter().collect();
    resolve_all(operator.as_ref(), &refs, tree, home)
}

pub mod accept;

#[cfg(test)]
mod tests;
