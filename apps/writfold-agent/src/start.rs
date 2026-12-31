//! Where a plain `writfold-agent` starts: which KB, which run.
//!
//! The KB is found by the order every command uses
//! (`writfold_kb::workspace::which`); when there is none, `~/kb` is created
//! on first start. A path that was named is never created. The run is `--run`, else the run Core
//! marks current here, else the only open run, else a new one; several open
//! runs and none current is a question for the operator, never a guess. In
//! a repository, a run of another project is neither (#1582): it is said.
//! Everything is asked of Core (`writfold_app::kb`, `writfold_kb`).
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use writfold_kb::declared::applies;
use writfold_kb::workspace::{Asked, Asker, Decision, which_or_create};
use writfold_runtime::git::start::{self, Does, Programs};

pub mod home_offer;
pub mod projects;

pub use writfold_kb::workspace::{SETTING, Via};

/// The KB chosen, and whether this start created it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Kb {
    pub root: PathBuf,
    pub via: Via,
    pub made: bool,
}

/// How the run was chosen.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum How {
    Flag,
    Current,
    Only,
    New,
}

/// The run chosen.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Run {
    pub id: String,
    pub how: How,
    /// The line for an open run that is another project's.
    pub passed: Option<String>,
}

/// [`Run::passed`] of this process's start, for the opening of the screen.
pub static PASSED: OnceLock<String> = OnceLock::new();

/// The KB and run summary line for this interactive start, drawn inside the
/// full screen's opening block instead of raw stderr (#984).
pub static KB_LINE: OnceLock<String> = OnceLock::new();

/// The Git top-level of `cwd`, as Core finds a repository.
pub(crate) fn top_level(cwd: &Path) -> Option<PathBuf> {
    writfold_kb::workspace::find_repo(cwd)
        .ok()
        .flatten()
        .map(|repo| repo.work_tree)
}

/// One line of what Git says of `cwd`, if it says anything.
fn git(cwd: &Path, args: &[&str]) -> Option<String> {
    let (subcommand, rest) = args.split_first()?;
    let does = Does::reading(subcommand, rest, Programs::Off);
    let mut command = start::operator(cwd, does, subcommand).ok()?;
    let out = command.args(rest).output().ok()?;
    let said = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (out.status.success() && !said.is_empty()).then_some(said)
}

/// The branch `cwd` is on, or `detached at` a short commit; none
/// outside a repository.
pub(crate) fn branch(cwd: &Path) -> Option<String> {
    git(cwd, &["symbolic-ref", "--short", "-q", "HEAD"]).or_else(|| {
        Some(format!(
            "detached at {}",
            git(cwd, &["rev-parse", "--short", "HEAD"])?
        ))
    })
}

/// The commit `cwd` is at and the branch it is on, each when there is one.
pub(crate) fn head(cwd: &Path) -> (Option<String>, Option<String>) {
    (
        git(cwd, &["rev-parse", "-q", "--verify", "HEAD"]),
        git(cwd, &["symbolic-ref", "--short", "-q", "HEAD"]),
    )
}

/// Make `dir` a KB: a Git repository, then Core's own `kb init`.
fn create(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let program = start::host_git().map_err(|why| why.to_string())?;
    let git = start::init(&program, dir)
        .output()
        .map_err(|e| format!("cannot run git to create {}: {e}", dir.display()))?;
    if !git.status.success() {
        return Err(format!(
            "git init failed in {}: {}",
            dir.display(),
            String::from_utf8_lossy(&git.stderr).trim()
        ));
    }
    let args = ["init".to_owned(), ".".to_owned()];
    let done = writfold_app::kb::main(&args, dir.to_path_buf());
    match done.code {
        0 => Ok(()),
        _ => Err(format!(
            "writfold kb init failed in {}: {}",
            dir.display(),
            done.stderr.trim()
        )),
    }
}

/// Refuse a work tree that is the home folder, a folder that holds it or
/// the file system's root: the sandbox hides home, and the tree is shown
/// (#936). `Err` is a message for the operator (exit 2); no flag lifts it.
pub fn tree(cwd: &Path, home: &Path) -> Result<(), String> {
    if !writfold_runtime::contain::holds_home(cwd, Some(home)) {
        return Ok(());
    }
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let what = if real(cwd) == real(home) {
        format!("your home folder ({})", cwd.display())
    } else {
        format!("{}, which holds your home folder", cwd.display())
    };
    Err(format!(
        "refused: the work tree would be {what}, and the sandbox is meant to hide home\nnext: start it inside a project: cd ~/path/to/project && writfold"
    ))
}

/// Refuse a work tree that is Writfold's own folder or lies in it, where a
/// command of this session could be held in the sandbox: it would see none
/// of the tree, and no tool writes there (#1450). `contained` is the
/// kernel's answer, which counts what is off and what a `no` covers.
pub fn own_tree(cwd: &Path, home: &Path, contained: bool) -> Result<(), String> {
    let real = std::fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_owned());
    if !crate::roots::own::inside(&real, Some(home)) || !contained {
        return Ok(());
    }
    Err(format!(
        "refused: {} is in Writfold's own folder, which no tool writes and no command in the sandbox sees; next: start in the folder above it, or in open (`writfold --open`) with nothing that keeps a command in the sandbox",
        cwd.display()
    ))
}

/// The KB to use, by the one order (`writfold_kb::workspace::which`); where
/// that finds none, `~/kb` is made. `Err` is a message for the operator
/// (exit 2).
pub fn kb(explicit: Option<PathBuf>, cwd: &Path, home: &Path) -> Result<Kb, String> {
    let variable = std::env::var_os("WRITFOLD_KB").map(PathBuf::from);
    chosen(explicit, variable.as_deref(), cwd, home)
}

fn chosen(
    explicit: Option<PathBuf>,
    variable: Option<&Path>,
    cwd: &Path,
    home: &Path,
) -> Result<Kb, String> {
    let asked = Asked {
        flag: explicit.as_deref(),
        variable,
        cwd,
        home: Some(home),
        asker: Asker::Person,
    };
    match which_or_create(asked, true).map_err(|why| why.to_string())? {
        Decision::Use(root, via) => Ok(Kb {
            root,
            via,
            made: false,
        }),
        Decision::Create(root) => {
            create(&root)?;
            Ok(Kb {
                root,
                via: Via::Home,
                made: true,
            })
        }
        Decision::None => Err("no knowledge base found".to_owned()),
    }
}

/// One open run, as `writfold kb runs --open --json` says it.
struct Open {
    id: String,
    title: String,
    current: bool,
}

fn open_runs(kb: &Path, cwd: &Path) -> Result<Vec<Open>, String> {
    let args = ["runs", "--open", "--json", "--kb"]
        .map(str::to_owned)
        .into_iter()
        .chain([kb.display().to_string()])
        .collect::<Vec<_>>();
    let out = writfold_app::kb::main(&args, cwd.to_path_buf());
    let json: serde_json::Value = serde_json::from_str(&out.stdout).map_err(|error| {
        format!(
            "cannot list the runs in {}: {} ({error})",
            kb.display(),
            out.stderr.trim()
        )
    })?;
    let rows = json["rows"].as_array().cloned().unwrap_or_default();
    Ok(rows
        .iter()
        .filter(|row| row["kind"] == "run")
        .filter_map(|row| {
            Some(Open {
                id: row["id"].as_str()?.to_owned(),
                title: row["text"].as_str().unwrap_or_default().to_owned(),
                current: row["flags"]
                    .as_array()
                    .is_some_and(|f| f.iter().any(|f| f == "current")),
            })
        })
        .collect())
}

/// The project name for a new run: the repository's directory name.
fn project_of(cwd: &Path) -> String {
    let dir = top_level(cwd).unwrap_or_else(|| cwd.to_path_buf());
    dir.file_name().map_or_else(
        || "project".to_owned(),
        |n| n.to_string_lossy().into_owned(),
    )
}

fn new_run(kb: &Path, cwd: &Path) -> Result<String, String> {
    let args = [
        "checkpoint",
        "--new-run",
        "--project",
        &project_of(cwd),
        "--task",
        "Harness session",
        "--note",
        "started by writfold-agent",
        "--kb",
        &kb.display().to_string(),
    ]
    .map(str::to_owned);
    let out = writfold_app::kb::main(&args, cwd.to_path_buf());
    out.stdout
        .split_whitespace()
        .find(|word| word.starts_with("run-"))
        .map(str::to_owned)
        .ok_or_else(|| {
            format!(
                "cannot start a run in {}: {}{}",
                kb.display(),
                out.stderr.trim(),
                out.stdout.trim()
            )
        })
}

/// The run to use in `kb`, started from `cwd`.
pub fn run(explicit: Option<String>, kb: &Path, cwd: &Path) -> Result<Run, String> {
    if let Some(id) = explicit {
        let (how, passed) = (How::Flag, None);
        return Ok(Run { id, how, passed });
    }
    let mut open = open_runs(kb, cwd)?;
    if let Some(at) = open.iter().position(|run| run.current) {
        return Ok(Run {
            id: open.swap_remove(at).id,
            how: How::Current,
            passed: None,
        });
    }
    let passed = others(kb, cwd, &mut open);
    match open.len() {
        0 => Ok(Run {
            id: new_run(kb, cwd)?,
            how: How::New,
            passed,
        }),
        1 => Ok(Run {
            id: open.remove(0).id,
            how: How::Only,
            passed,
        }),
        _ => {
            let list: Vec<String> = open
                .iter()
                .map(|run| format!("  {}  {}", run.id, run.title))
                .collect();
            Err(format!(
                "{} runs are open in {} and none is current here:\n{}\npick one with --run ID",
                open.len(),
                kb.display(),
                list.join("\n")
            ))
        }
    }
}

/// Take the runs of another project out of `open`, and say which one was
/// passed over: the shared pointer's, else the first. A KB that cannot be
/// read here leaves the list as it is.
fn others(kb: &Path, cwd: &Path, open: &mut Vec<Open>) -> Option<String> {
    let ws = writfold_kb::workspace::discover(Some(kb), cwd).ok()?;
    let shared = applies::not_taken(&ws, &ws.seat);
    let mut first = None;
    open.retain(|run| {
        let about = applies::about(&ws, &ws.seat, &run.id);
        if !about && first.is_none() {
            first = Some(run.id.clone());
        }
        about
    });
    shared.or_else(|| first.map(|id| applies::passed(&ws, &id)))
}

/// The line that says what was chosen, and one for a run passed over.
pub fn line(kb: &Kb, run: &Run) -> String {
    let via = match kb.via {
        Via::Flag => "--kb",
        Via::Variable => "WRITFOLD_KB",
        Via::Above => "found above",
        Via::Project => "project setting",
        Via::Home => "~/kb",
    };
    let how = match run.how {
        How::Flag => "--run",
        How::Current => "current",
        How::Only => "the only open run",
        How::New => "new",
    };
    let passed = (run.passed.as_ref()).map_or_else(String::new, |line| format!("\n{line}"));
    format!(
        "KB {} ({via}{}), run {} ({how}){passed}",
        kb.root.display(),
        if kb.made { ", just created" } else { "" },
        run.id
    )
}

#[cfg(test)]
mod tests;
