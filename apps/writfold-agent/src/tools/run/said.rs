//! What a `run` result says after the command's own output.
use super::*;
use std::collections::HashSet;
use std::sync::Mutex;
use writfold_core::native::approval::Mode;
use writfold_harness_view::decide;

/// Classify a completed `run` command into its closed `ResultClass` (#1514).
pub(super) fn classify(ended: &Ended, attributed: Attribution, open: bool) -> ResultClass {
    match (ended, attributed) {
        (Ended::TimedOut, _) => ResultClass::Timeout,
        (_, Attribution::Violation) => ResultClass::SandboxDenied,
        (Ended::NotStarted(_), _) if !open => ResultClass::SandboxDenied,
        (Ended::NotStarted(_) | Ended::Cancelled, _) => ResultClass::OtherError,
        (Ended::Exited(Some(0)), _) => ResultClass::Ok,
        (Ended::Exited(_), _) => ResultClass::NonzeroExit,
    }
}

/// A word of a command's output, with nothing in it that draws.
pub(super) fn plain(word: &str) -> String {
    decide::escape(word)
}

/// The lines of a result that are the same for every command: each agent's
/// model reads one once, until the mode, the folders shown or its own
/// context change (#1583). A receipt holds what they say every time.
#[derive(Default)]
pub struct Once(Mutex<Said>);

#[derive(Default)]
struct Said {
    mode: Option<Mode>,
    folders: String,
    lines: HashSet<(AgentId, String)>,
}

impl Once {
    pub fn follow(&self, mode: Mode) {
        if let Ok(mut said) = self.0.lock()
            && said.mode.replace(mode) != Some(mode)
        {
            said.lines.clear();
        }
    }

    pub fn forget(&self) {
        if let Ok(mut said) = self.0.lock() {
            said.lines.clear();
        }
    }

    /// The folders the session shows as a command starts.
    pub(super) fn shown(&self, folders: String) {
        if let Ok(mut said) = self.0.lock()
            && said.folders != folders
        {
            said.folders = folders;
            said.lines.clear();
        }
    }

    fn first(&self, agent: AgentId, line: &str) -> bool {
        (self.0.lock()).map_or(true, |mut said| said.lines.insert((agent, line.to_owned())))
    }
}

/// Append the attribution lines and return `(status, extra_did)`.
fn write_attribution(
    (open, could_write): (bool, bool),
    observed: &blame::Observed,
    known: &inventory::Known,
    text: &mut String,
) -> (Option<Status>, Option<Did>) {
    let (attributed, changed, unseen) = (observed.attributed, &observed.own, &observed.unseen);
    let listed = first(changed);
    match attributed {
        Attribution::Clean if (could_write || open) && !unseen.is_empty() => {
            text.push_str("changed nothing outside the folders not observed\n");
            (None, None)
        }
        Attribution::Clean => {
            text.push_str("changed nothing on disk\n");
            (None, None)
        }
        Attribution::Changed(_) => {
            let files = Did::Changed {
                files: u64::try_from(changed.len()).unwrap_or(u64::MAX),
            };
            let n = changed.len();
            let noun = if n == 1 { "file" } else { "files" };
            text.push_str(&format!(
                "changed while it ran: {n} {noun} (observed by the host)\n"
            ));
            observed_lines(&observed.observed_files, observed.omitted_digests, text);
            (None, Some(files))
        }
        Attribution::Beside(_) => {
            text.push_str(&format!(
                "changed while it ran, by it or by another program: {listed} (it was not contained)\n"
            ));
            (None, Some(Did::Unattributed))
        }
        Attribution::Unknown => {
            text.push_str(&observed.why.lines(&known.told));
            (None, Some(Did::Unknown))
        }
        Attribution::Violation => {
            let whole = every(changed);
            text.push_str(&format!(
                "violation: it changed what it had no right to: {whole}\n"
            ));
            (Some(Status::Error), None)
        }
    }
}

/// The result: what the command printed, then one line for each thing it
/// did, which are also the first words of its receipt (#908).
pub(super) fn report(
    (ended, open, could_write, limit): (Ended, bool, bool, Duration),
    observed: &blame::Observed,
    (known, agent): (&inventory::Known, AgentId),
    text: &mut String,
) -> Outcome {
    let ended = match ended {
        Ended::Exited(code) => Did::Exit(code),
        Ended::TimedOut => Did::TimedOut {
            after_s: limit.as_secs(),
        },
        Ended::Cancelled => Did::Stopped,
        Ended::NotStarted(why) => return failed(format!("the command did not start: {why}")),
    };
    text.push_str(&format!("\n{}", ended.words()));
    text.push_str(match ended {
        Did::TimedOut { .. } | Did::Stopped => {
            ": the command and every process it started were stopped\n"
        }
        _ => "\n",
    });
    if !open && ended == Did::Exit(Some(127)) && barred::unloaded(text).is_none() {
        text.push_str("the shell did not find a program on the sandbox's path\n");
        text.push_str(barred::TOOL_ROOTS);
        text.push('\n');
    }
    let mut status = match ended {
        Did::TimedOut { .. } | Did::Stopped => Status::Error,
        _ => Status::Ok,
    };
    let mut did = vec![ended];
    let (override_status, extra) = write_attribution((open, could_write), observed, known, text);
    if let Some(s) = override_status {
        status = s;
    }
    if let Some(d) = extra {
        did.push(d);
    }
    if !observed.elsewhere.is_empty() {
        text.push_str(&by_another(&observed.elsewhere, observed.cached));
    }
    let once = |line: &str| known.once.first(agent, line);
    beside(&observed.unseen, observed.same, (&once, text));
    if !open {
        let note = "what the command read is not recorded\n";
        if once(note) {
            text.push_str(note);
        }
    }
    if open {
        outside(&once, text);
        did.push(Did::Unobserved);
    }
    Outcome {
        pictures: Vec::new(),
        status,
        text: std::mem::take(text),
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Unknown,
            lines: None,
        },
        did,
    }
}

/// Format one 32-byte digest as hex.
fn hex32(bytes: &[u8; 32]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Format observed changed files with before/after digests (#1740).
fn observed_lines(files: &[blame::ChangedFile], omitted: bool, text: &mut String) {
    for file in files {
        let name = file.path.display();
        if file.digest_omitted {
            text.push_str(&format!("  {name}   (digest omitted)\n"));
            continue;
        }
        let before = if file.absent_before {
            "absent".to_owned()
        } else if let Some(dig) = &file.before {
            format!("sha256 {}", hex32(dig))
        } else {
            "unknown".to_owned()
        };
        let after = if file.absent_after {
            "absent".to_owned()
        } else if let Some(dig) = &file.after {
            format!("sha256 {}", hex32(dig))
        } else {
            "unknown".to_owned()
        };
        text.push_str(&format!("  {name}   {before} -> {after}\n"));
    }
    if omitted {
        text.push_str("digests omitted beyond 64 files / 16 MiB\n");
    }
}

/// That nothing outside the work tree was looked at.
fn outside(once: &dyn Fn(&str) -> bool, text: &mut String) {
    let line = format!(
        "{} outside the work tree: it ran outside the sandbox\n",
        Did::Unobserved.words()
    );
    if once(&line) {
        text.push_str(&line);
    }
}

/// The first twenty of `paths`, as a result lists them: Git's own files
/// are counted, and what steers Git, a ref or a `HEAD` among them is named
/// (#1583).
pub(super) fn first(paths: &[PathBuf]) -> String {
    let (own, named): (Vec<&PathBuf>, Vec<&PathBuf>) =
        paths.iter().partition(|path| gits_own(path));
    let mut listed = every(named.into_iter().take(20));
    if !own.is_empty() {
        let and = if listed.is_empty() { "" } else { ", and " };
        listed.push_str(&format!("{and}{} of Git's own files", own.len()));
    }
    listed
}

/// Paths as they are listed, twenty at most.
fn every<'a>(paths: impl IntoIterator<Item = &'a PathBuf>) -> String {
    let listed: Vec<String> = (paths.into_iter().take(20))
        .map(|path| path.display().to_string())
        .collect();
    listed.join(", ")
}

/// A path under `.git/` that neither steers Git nor is a ref or a `HEAD`,
/// in the repository, a module of it or a work tree of it.
fn gits_own(path: &Path) -> bool {
    let mut parts = path.components().map(|part| part.as_os_str().to_str());
    if !parts.any(|part| part == Some(".git")) {
        return false;
    }
    let rest: Vec<&str> = parts.map(|part| part.unwrap_or_default()).collect();
    !steers(within(&rest))
}

/// `rest` within the Git directory it is in: a module's name may hold
/// folders, and ends where a Git directory's own entry begins.
fn within<'a>(rest: &'a [&'a str]) -> &'a [&'a str] {
    const ENTRIES: [&str; 8] = [
        "config", "hooks", "info", "HEAD", "refs", "logs", "objects", "index",
    ];
    match rest {
        ["worktrees", _, inner @ ..] => inner,
        ["modules", _, inner @ ..] => {
            let at = inner.iter().position(|part| ENTRIES.contains(part));
            within(at.and_then(|at| inner.get(at..)).unwrap_or(inner))
        }
        _ => rest,
    }
}

fn steers(rest: &[&str]) -> bool {
    matches!(
        rest,
        ["config" | "config.worktree" | "HEAD"]
            | ["hooks", ..]
            | ["info", "attributes" | "exclude"]
            | ["refs", "heads" | "tags" | "remotes", _, ..]
    )
}

/// The line for what changed that the command could not have changed: told,
/// never as its own and never as an error (#954).
fn by_another(paths: &[PathBuf], cached: bool) -> String {
    let when = if cached {
        "since the last command,"
    } else {
        "meanwhile"
    };
    let count = match paths.len() {
        1 => "1 path".to_owned(),
        n => format!("{n} paths"),
    };
    format!(
        "{when} {count} changed that this command could not write: {}\n",
        first(paths)
    )
}

/// What stands beside the list of changes: the files written again with
/// the bytes they had, and the folders not observed.
fn beside(unseen: &[PathBuf], same: usize, (once, text): (&dyn Fn(&str) -> bool, &mut String)) {
    if same > 0 {
        let files = if same == 1 { "file" } else { "files" };
        text.push_str(&format!("{same} {files} rewritten with the same bytes\n"));
    }
    if !unseen.is_empty() {
        let line = not_observed(unseen);
        if once(&line) {
            text.push_str(&line);
        }
    }
}

/// How many folders a result names before it only counts them.
const NAMED: usize = 5;

/// The one line that says what was declared out of the inventory (#955).
fn not_observed(unseen: &[PathBuf]) -> String {
    // A folder's name is shown with nothing in it that draws.
    let named: Vec<String> = (unseen.iter().take(NAMED))
        .map(|path| format!("{}/", decide::escape(&path.display().to_string())))
        .collect();
    let more = match unseen.len().saturating_sub(named.len()) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    let named = named.join(", ");
    format!("not observed: {named}{more} (ignored by Git)\n")
}
