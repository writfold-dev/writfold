//! What a `run` result says after the command's own output.
use super::*;
use writfold_harness_view::decide;

/// A word of a command's output, with nothing in it that draws.
pub(super) fn plain(word: &str) -> String {
    decide::escape(word)
}

/// The result: what the command printed, then one line for each thing it
/// did, which are also the first words of its receipt (#908).
pub(super) fn report(
    (ended, open, could_write, limit): (Ended, bool, bool, Duration),
    observed: &blame::Observed,
    told: &std::sync::atomic::AtomicBool,
    text: &mut String,
) -> Outcome {
    let (attributed, changed, unseen) = (observed.attributed, &observed.own, &observed.unseen);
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
    // The shell's own word for a program it did not find.
    // A loader that cannot load exits 127 too, and has its own note.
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
    let listed = first(changed);
    match attributed {
        // A command that could write may have written where no one looked.
        Attribution::Clean if (could_write || open) && !unseen.is_empty() => {
            text.push_str("changed nothing outside the folders not observed\n");
        }
        Attribution::Clean => text.push_str("changed nothing on disk\n"),
        Attribution::Changed(_) => {
            let files = Did::Changed {
                files: u64::try_from(changed.len()).unwrap_or(u64::MAX),
            };
            text.push_str(&format!("{}: {listed}\n", files.words()));
            did.push(files);
        }
        // Not contained: nothing tells its writes from another program's
        // (#1311), so they are told and nobody is blamed.
        Attribution::Beside(_) => {
            text.push_str(&format!(
                "changed while it ran, by it or by another program: {listed} (it was not contained)\n"
            ));
            did.push(Did::Unattributed);
        }
        Attribution::Unknown => {
            text.push_str(&observed.why.lines(told));
            did.push(Did::Unknown);
        }
        Attribution::Violation => {
            text.push_str(&format!(
                "violation: it changed what it had no right to: {listed}\n"
            ));
            status = Status::Error;
        }
    }
    if !observed.elsewhere.is_empty() {
        text.push_str(&by_another(&observed.elsewhere, observed.cached));
    }
    beside(unseen, observed.same, text);
    if open {
        text.push_str(&format!(
            "{} outside the work tree: it ran outside the sandbox\n",
            Did::Unobserved.words()
        ));
        did.push(Did::Unobserved);
    }
    Outcome {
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

/// The first twenty of `paths`, as a result lists them.
fn first(paths: &[PathBuf]) -> String {
    let listed: Vec<String> = (paths.iter().take(20))
        .map(|path| path.display().to_string())
        .collect();
    listed.join(", ")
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
fn beside(unseen: &[PathBuf], same: usize, text: &mut String) {
    if same > 0 {
        let files = if same == 1 { "file" } else { "files" };
        text.push_str(&format!("{same} {files} rewritten with the same bytes\n"));
    }
    if !unseen.is_empty() {
        text.push_str(&not_observed(unseen));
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
