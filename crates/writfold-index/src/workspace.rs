//! Finding the KB root, its repository, and the Git executable.
pub mod look;
mod which;
pub use which::{
    Asked, Asker, Decision, SCHEMA as SETTING_SCHEMA, SETTING, Via, fallback, which,
    which_or_create,
};
pub mod seat;
pub use seat::HostWitness;
pub mod sync_config;
pub mod sync_state;

use crate::error::{KbError, Result};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use writfold_domain::ByteCount;
use writfold_runtime::fs::{ContainedRoot, FsError, PinnedFile, RelativePath};
use writfold_runtime::git::start::Programs;
use writfold_runtime::git::{GitBudgets, GitExecutable, KbRepository};
use writfold_runtime::process::{ProcessError, ProcessSupervisor};

pub static CANCELLED: AtomicBool = AtomicBool::new(false);
static SUPERVISOR: LazyLock<std::result::Result<ProcessSupervisor, ProcessError>> =
    LazyLock::new(ProcessSupervisor::enable);
const EXECUTABLE_LIMIT: u64 = 256 << 20;

/// The process-wide supervisor every spawned command runs under.
pub fn supervisor() -> Result<&'static ProcessSupervisor> {
    SUPERVISOR
        .as_ref()
        .map_err(|error| KbError::Usage(format!("process supervision unavailable: {error}")))
}

/// The repository a KB root lives in. `prefix` is the root's path inside the
/// work tree, empty or ending in `/`.
#[derive(Clone, Debug)]
pub struct Repo {
    pub work_tree: PathBuf,
    pub git_dir: PathBuf,
    pub prefix: String,
}

impl Repo {
    pub fn reads(&self) -> KbRepository<'_> {
        KbRepository {
            git_dir: &self.git_dir,
            work_tree: Some(&self.work_tree),
            programs: Programs::Off,
        }
    }

    /// The pathspec naming the whole KB root.
    pub fn pathspec(&self) -> &str {
        if self.prefix.is_empty() {
            "."
        } else {
            self.prefix.trim_end_matches('/')
        }
    }
}

/// Who asked for `--allow-secret-shape` (#1824, #1716): only the operator's
/// own typed command or harness answer holds; from a model or unwitnessed
/// it sets nothing aside.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SecretBypass {
    None,
    OperatorTyped,
    OperatorAnswer,
    Model,
    Unwitnessed,
}

#[expect(
    clippy::derivable_impls,
    reason = "xtask opaque-macro flags the #[default] attribute on enum variants"
)]
impl Default for SecretBypass {
    fn default() -> Self {
        Self::None
    }
}

impl SecretBypass {
    /// Whether this caller's `--allow-secret-shape` sets the secret check aside.
    pub fn holds(self) -> bool {
        matches!(self, Self::OperatorTyped | Self::OperatorAnswer)
    }
}

/// A located KB: its root and, when it is under Git, its repository.
#[derive(Clone, Debug)]
pub struct Workspace {
    pub root: PathBuf,
    pub repo: Option<Repo>,
    /// Who is asking ([`seat`]): the work tree enclosing the
    /// working directory, and the session once the caller names it (a
    /// hook from its event, the binary from `$WRITFOLD_SESSION`).
    pub seat: seat::Seat,
    /// A hook is asking: it waits [`crate::index::busy::BRIEF_WAIT`] for
    /// a builder of the index and builds none itself (#1226).
    pub hook: bool,
    /// What this command has seen of the tree (#1228); shares nothing
    /// unless the command only reads.
    pub look: look::SharedLook,
    /// The files this command wrote (`Workspace::apply`, in [`crate::write`]), by clones too.
    pub made: Made,
    /// Who passed `--allow-secret-shape` for this invocation (#1824).
    pub secret_bypass: SecretBypass,
}

/// What one command did that its answer has to say.
#[derive(Debug, Default)]
pub struct Trace {
    /// The files it wrote, relative to the KB's root.
    pub written: Vec<String>,
    /// The run it took from a pointer, naming none, and the pointer (#1718).
    pub chose: Option<(String, &'static str)>,
    /// What it says of the commits it made or did not make (#1724).
    pub commits: Vec<String>,
}

pub type Made = std::sync::Arc<std::sync::Mutex<Trace>>;

impl Workspace {
    /// The files this command wrote so far.
    pub fn written(&self) -> Vec<String> {
        self.trace().written.clone()
    }

    /// What it did so far.
    pub fn trace(&self) -> std::sync::MutexGuard<'_, Trace> {
        self.made.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub fn is_root(path: &Path) -> bool {
    path.join("inventory").join("assets").is_dir()
}

/// The KB a person's command is about ([`which`]), opened; `explicit` is
/// `--kb`.
pub fn discover(explicit: Option<&Path>, cwd: &Path) -> Result<Workspace> {
    opened(explicit, cwd, Asker::Person)
}

/// [`discover`] for a hook or a guard, which `~/kb` does not answer.
pub fn discover_hooked(explicit: Option<&Path>, cwd: &Path) -> Result<Workspace> {
    opened(explicit, cwd, Asker::Hook)
}

fn opened(explicit: Option<&Path>, cwd: &Path, asker: Asker) -> Result<Workspace> {
    let found = which::which_here(explicit, cwd, asker)?;
    let (root, _) = found.ok_or_else(|| {
        KbError::NoKb(
            "no KB found: pass --kb DIR, set WRITFOLD_KB, name one in .writfold/kb.toml, run inside a KB, or create one here: writfold kb init".into(),
        )
    })?;
    let root = std::fs::canonicalize(root)?;
    let repo = find_repo(&root)?;
    let mut ws = Workspace {
        root,
        repo,
        seat: seat::Seat::default(),
        hook: false,
        look: look::SharedLook::default(),
        made: Made::default(),
        secret_bypass: SecretBypass::None,
    };
    ws.seat = seat::Seat::at(&ws, None, cwd);
    Ok(ws)
}

/// The nearest enclosing work tree and its Git directory (a `.git`
/// directory, or the one a `.git` file points at).
#[expect(
    clippy::map_err_ignore,
    reason = "StripPrefixError carries no data; the refusal names the cause"
)]
pub fn find_repo(root: &Path) -> Result<Option<Repo>> {
    for dir in root.ancestors() {
        let dot = dir.join(".git");
        let git_dir = if dot.is_dir() {
            dot
        } else if dot.is_file() {
            let text = crate::files::text(&dot)?;
            let target = text
                .lines()
                .find_map(|line| line.strip_prefix("gitdir: "))
                .ok_or_else(|| KbError::NoKb(format!("{} is not a gitdir file", dot.display())))?;
            dir.join(target.trim())
        } else {
            continue;
        };
        let relative = root
            .strip_prefix(dir)
            .map_err(|_| KbError::NoKb("root outside work tree".into()))?;
        let mut prefix = String::new();
        for part in relative.components() {
            let part = part
                .as_os_str()
                .to_str()
                .ok_or_else(|| KbError::NoKb("non-UTF-8 KB path".into()))?;
            prefix.push_str(part);
            prefix.push('/');
        }
        return Ok(Some(Repo {
            work_tree: dir.to_path_buf(),
            git_dir: std::fs::canonicalize(git_dir)?,
            prefix,
        }));
    }
    Ok(None)
}

/// The Git executable this process uses: `$WRITFOLD_GIT`, else `git` on
/// `PATH`. Its bytes are read once for the process ([`GitTool::locate`]) and
/// the same descriptor is used from then on, checked unchanged before every
/// start (#1228).
pub struct GitTool {
    held: &'static GitExecutable<'static>,
}

/// The executables this process has admitted, by their resolved path. One
/// that changed is admitted again, and the old one stays held: whoever has it
/// is refused at its next start.
static HELD: Mutex<Vec<(PathBuf, &'static GitExecutable<'static>)>> = Mutex::new(Vec::new());

impl GitTool {
    pub fn locate() -> Result<Self> {
        let path = match std::env::var_os("WRITFOLD_GIT") {
            Some(path) => PathBuf::from(path),
            None => {
                let search = std::env::var_os("PATH")
                    .ok_or_else(|| KbError::Usage("PATH is not set; cannot find git".into()))?;
                writfold_runtime::git::start::find(&search, |_| false).ok_or_else(|| {
                    KbError::Usage("git was not found on PATH (or set WRITFOLD_GIT)".into())
                })?
            }
        };
        let path = std::fs::canonicalize(path)?;
        let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
        let known = (held.iter())
            .find(|(at, git)| *at == path && git.hand_out_again().is_ok())
            .map(|(_, git)| *git);
        if let Some(held) = known {
            return Ok(Self { held });
        }
        let git = admit_held(&path)?;
        held.retain(|(at, _)| *at != path);
        held.push((path, git));
        Ok(Self { held: git })
    }

    pub fn admit(&self) -> Result<GitExecutable<'_>> {
        Ok(self.held.hand_out_again()?)
    }
}

/// Admit the executable at `path`, to be held for the life of the process.
fn admit_held(path: &Path) -> Result<&'static GitExecutable<'static>> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else {
        return Err(KbError::Usage("unusable git path".into()));
    };
    let name = RelativePath::new(name).map_err(FsError::from)?;
    let file: &'static PinnedFile = Box::leak(Box::new(ContainedRoot::open(dir)?.pin(&name)?));
    let limit = ByteCount::new(EXECUTABLE_LIMIT)?;
    let git = GitExecutable::admit_for_process(file, limit, supervisor()?)?;
    Ok(Box::leak(Box::new(git)))
}

/// Output limits and the deadline for one KB Git read: 60 s, and in a
/// hook what the hook has left for its work (#1272) or for its reads of
/// Git (#1550), so that a Git that does not answer ends the read and not
/// the hook.
pub fn budgets() -> Result<GitBudgets> {
    let ends = writfold_runtime::git::reads::end();
    let left = [
        crate::deadline::work_left(),
        ends.map(|end| end.saturating_duration_since(std::time::Instant::now())),
    ];
    let within = (left.into_iter().flatten()).fold(Duration::from_secs(60), Duration::min);
    Ok(GitBudgets::new(
        ByteCount::new(512 << 20)?,
        ByteCount::new(1 << 16)?,
        ByteCount::new(64 << 20)?,
        within,
    ))
}

/// A quoted value from the existing Writfold user configuration.
/// The lines of the user configuration file that are not `key = "value"`
/// (blank lines and `#` comments aside), each as a compact diagnostic:
/// such a line is ignored, so it is named once per process on stderr.
pub fn config_warnings(shown: &str, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let ok = line.split_once('=').is_some_and(|(key, value)| {
            let value = value.trim();
            !key.trim().is_empty()
                && value.len() > 1
                && value.starts_with('"')
                && value.ends_with('"')
        });
        if ok {
            continue;
        }
        let why = "this line is not key = \"value\" and is ignored".to_owned();
        let mut d = writfold_sources::diag::Diagnostic::new(
            writfold_sources::diag::Severity::Warning,
            "syntax.expected",
            shown,
            why,
        );
        let len = u32::try_from(line.chars().count()).unwrap_or(0);
        d.at = Some(writfold_sources::diag::At {
            line: u32::try_from(n + 1).unwrap_or(0),
            col: 1,
            len,
        });
        d.help("write it as theme = \"dark\"".into());
        out.push(writfold_sources::diag::line(&d));
    }
    out
}

pub fn user_config(wanted: &str) -> Option<String> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    let path = base.join("writfold/config.toml");
    let text = crate::files::text(&path).ok()?;
    static WARNED: std::sync::Once = std::sync::Once::new();
    WARNED.call_once(|| {
        for warning in config_warnings(&path.display().to_string(), &text) {
            eprintln!("writfold: warning: {warning}");
        }
    });
    text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        let value = value.trim();
        (key.trim() == wanted && value.len() > 1 && value.starts_with('"') && value.ends_with('"'))
            .then(|| value[1..value.len() - 1].to_owned())
    })
}
