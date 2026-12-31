//! Running one gate command: the argv as written (never through a shell),
//! in the definition's working directory, with the user's environment plus
//! `WRITFOLD_GATE` and `WRITFOLD_GATE_ARTIFACTS`, stdin at end of file, a
//! timeout, and the last bytes of stdout and stderr kept. The process group
//! is supervised by the runtime: nothing it starts outlives it.
use super::contain::Guard;
use super::def::Definition;
use super::places::{Places, expand};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::Ordering;
use std::time::Duration;
use writfold_core::gate::Ending;
use writfold_runtime::process::{Tail, TailLimits, Tailed, TailedEnd, run_tailed_until};

/// Bytes kept from the end of each stream.
pub const TAIL: usize = 64 << 10;
/// Between TERM and KILL at the deadline.
const GRACE: Duration = Duration::from_secs(5);

/// The error of a command the operator stopped (#871): no outcome.
pub const STOPPED: &str = "stopped by the operator before it ended";

/// What one evaluation observed.
#[derive(Clone, Debug)]
pub struct Evaluation {
    pub ending: Ending,
    pub exit_code: Option<i32>,
    pub signal: Option<i32>,
    pub timed_out: bool,
    /// Why the command could not be started or supervised.
    pub error: Option<String>,
    /// Whether the command ran in the sandbox ([`super::contain`], #456);
    /// `None` when no command ran.
    pub contained: Option<bool>,
    pub duration_ms: u64,
    pub stdout: Tail,
    pub stderr: Tail,
}

/// Run `argv` (as recorded) for `gate` in `workdir` under `top`, with its
/// placeholders expanded from `places`.
pub fn execute(
    gate: &str,
    argv: &[String],
    workdir: &str,
    timeout_seconds: u64,
    top: &Path,
    (places, guard): (&Places<'_>, Option<&Guard<'_>>),
) -> Evaluation {
    let started = std::time::Instant::now();
    let failed = |why: String| Evaluation {
        ending: Ending::Error,
        exit_code: None,
        signal: None,
        timed_out: false,
        error: Some(why),
        contained: Some(false),
        duration_ms: millis(started.elapsed()),
        stdout: Tail::default(),
        stderr: Tail::default(),
    };
    let dir = top.join(workdir);
    if !dir.is_dir() {
        return failed(format!("working directory {workdir} does not exist"));
    }
    let argv = expand(argv, places);
    let Some((program, args)) = argv.split_first() else {
        return failed("empty argv".into());
    };
    let program = if program.contains('/') {
        dir.join(program)
    } else {
        program.into()
    };
    let mut vars: Vec<(&str, String)> = vec![
        ("WRITFOLD_GATE", gate.to_owned()),
        ("WRITFOLD_GATE_DIR", places.gate.display().to_string()),
    ];
    if let Some(artifacts) = places.artifacts {
        vars.push(("WRITFOLD_GATE_ARTIFACTS", artifacts.display().to_string()));
        vars.push((
            crate::matching::listing::DECLS_VAR,
            artifacts
                .join(super::declarations::FILE_NAME)
                .display()
                .to_string(),
        ));
    }
    if let Some(record) = places.record {
        vars.push((crate::matching::listing::RECORD_VAR, record.to_owned()));
    }
    if let Some(candidate) = places.candidate {
        vars.push(("WRITFOLD_CANDIDATE", candidate.display().to_string()));
    }
    if let Some(kb) = places.kb {
        vars.push(("WRITFOLD_KB", kb.display().to_string()));
    }
    if let Some(run) = places.run {
        vars.push(("WRITFOLD_RUN", run.to_owned()));
    }
    let mut command = match guard {
        None => open(&program, args, &dir, &vars, places),
        Some(guard) => match sandboxed(guard, (&program, args), (top, &dir), &vars, places) {
            Ok(command) => command,
            Err(why) => return failed(why),
        },
    };
    let limits = TailLimits {
        tail: TAIL,
        timeout: Duration::from_secs(timeout_seconds),
        grace: GRACE,
    };
    let supervisor = match crate::workspace::supervisor() {
        Ok(s) => s,
        Err(error) => return failed(error.to_string()),
    };
    let asked = guard.and_then(|guard| guard.stop);
    let stop = || asked.is_some_and(|flag| flag.load(Ordering::SeqCst));
    match run_tailed_until(&mut command, limits, supervisor, &stop) {
        Ok(done) => observed(done, guard.is_some()),
        Err(error) => failed(format!("could not run {}: {error}", argv[0])),
    }
}

/// What a command that started came to.
fn observed(done: Tailed, contained: bool) -> Evaluation {
    let (ending, exit_code, signal) = match done.end {
        TailedEnd::Exited(code) => (Ending::Exited(code), Some(code), None),
        TailedEnd::Signaled(n) => (Ending::Signaled, None, Some(n)),
        TailedEnd::TimedOut => (Ending::TimedOut, None, None),
        TailedEnd::Stopped => (Ending::Error, None, None),
    };
    Evaluation {
        ending,
        exit_code,
        signal,
        timed_out: done.end == TailedEnd::TimedOut,
        error: (done.end == TailedEnd::Stopped).then(|| STOPPED.to_owned()),
        contained: Some(contained),
        duration_ms: millis(done.elapsed),
        stdout: done.stdout,
        stderr: done.stderr,
    }
}

fn millis(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

/// Run a repository gate's definition as it stands on `top`.
pub fn run(
    d: &Definition,
    top: &Path,
    artifacts: &Path,
    (record, base): (Option<&str>, Option<&str>),
    (kb, run): (Option<&Path>, Option<&str>),
    guard: Option<&Guard<'_>>,
) -> Evaluation {
    let places = Places {
        gate: &d.dir,
        artifacts: Some(artifacts),
        candidate: None,
        source: None,
        base,
        record,
        kb,
        run,
    };
    execute(
        &d.id,
        &d.argv,
        &d.workdir,
        d.timeout_seconds,
        top,
        (&places, guard),
    )
}

/// Run a candidate gate's definition against the payload file
/// `candidate`, in its working directory under the KB root `root`.
pub fn run_on_candidate(
    d: &Definition,
    root: &Path,
    (candidate, source): (&Path, &Path),
) -> Evaluation {
    let places = Places {
        gate: &d.dir,
        artifacts: None,
        candidate: Some(candidate),
        source: Some(source),
        base: None,
        record: None,
        kb: Some(root),
        run: None,
    };
    execute(
        &d.id,
        &d.argv,
        &d.workdir,
        d.timeout_seconds,
        root,
        (&places, None),
    )
}

/// The command as it always ran: the user's environment plus the gate's
/// variables.
fn open(
    program: &std::path::Path,
    args: &[String],
    dir: &Path,
    vars: &[(&str, String)],
    places: &Places<'_>,
) -> Command {
    let mut command = Command::new(program);
    command.args(args).current_dir(dir);
    for (name, value) in vars {
        command.env(name, value);
    }
    if places.record.is_none() {
        command.env_remove(crate::matching::listing::RECORD_VAR);
    }
    if places.artifacts.is_none() {
        command.env_remove(crate::matching::listing::DECLS_VAR);
    }
    command
}

/// What stays read-only of the submodules the writable places hold: the
/// `.git` of one that has it, else its folder, which is empty until Git
/// fills it (#1518).
fn of_submodules(
    top: &Path,
    writable: &[PathBuf],
    submodules: &[String],
) -> Result<Vec<PathBuf>, String> {
    let held = |at: &Path| writable.iter().any(|out| at.starts_with(out));
    let mut keep = Vec::new();
    for name in submodules {
        let at = top.join(name);
        let dot = at.join(".git");
        let linked = || std::fs::canonicalize(&at).ok().as_ref() != Some(&at);
        if held(&at) && at.symlink_metadata().is_ok() && linked() {
            return Err(format!(
                "an output holds the submodule {name}, whose place is a link or lies behind one: put its folder back, or declare an output beside it"
            ));
        }
        if !held(&dot) {
            continue;
        }
        if dot.symlink_metadata().is_ok() {
            keep.push(dot);
        } else if !held(&at) {
            // An output inside a submodule that is not checked out.
            continue;
        } else if at.symlink_metadata().is_ok() {
            keep.push(at);
        } else {
            return Err(format!(
                "an output holds the submodule {name}, which has no folder: run `git submodule update --init -- {name}`, or declare an output beside it"
            ));
        }
    }
    Ok(keep)
}

/// The command in the sandbox: the tree read-only, its declared outputs and
/// `{artifacts}` writable, and a clean environment.
fn sandboxed(
    guard: &Guard<'_>,
    (program, args): (&std::path::Path, &[String]),
    (top, dir): (&Path, &Path),
    vars: &[(&str, String)],
    places: &Places<'_>,
) -> Result<Command, String> {
    let mut writable = super::contain::outputs(top, guard.cover)?;
    let artifacts = places
        .artifacts
        .map(std::fs::canonicalize)
        .transpose()
        .map_err(|e| e.to_string())?;
    writable.extend(artifacts);
    let top = std::fs::canonicalize(top).map_err(|e| e.to_string())?;
    let more = writfold_runtime::contain::Folders {
        keep: of_submodules(&top, &writable, &guard.submodules)?,
        ..Default::default()
    };
    let argv: Vec<String> = std::iter::once(program.display().to_string())
        .chain(args.iter().cloned())
        .collect();
    let env: Vec<(String, String)> = vars
        .iter()
        .map(|(n, v)| ((*n).to_owned(), v.clone()))
        .collect();
    Ok(writfold_runtime::git::host::sandboxed(
        &writfold_runtime::contain::Spec {
            tree: &top,
            kb: guard.kb,
            write: false,
            network: guard.network,
            more: &more,
            outputs: &writable,
            tools: guard.tools,
            cwd: dir,
            env: &env,
            argv: &argv,
        },
    ))
}
