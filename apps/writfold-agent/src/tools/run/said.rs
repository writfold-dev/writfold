//! What a `run` result says after the command's own output.
use super::*;

/// The result: what the command printed, then one line for each thing it
/// did, which are also the first words of its receipt (#908).
pub(super) fn report(
    (ended, open, limit): (Ended, bool, Duration),
    attributed: Attribution,
    changed: &[PathBuf],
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
    // The shell's own word for a program it did not find.
    if !open && ended == Did::Exit(Some(127)) {
        text.push_str("the shell did not find a program on the sandbox's path\n");
        text.push_str(barred::TOOL_ROOTS);
        text.push('\n');
    }
    let mut status = match ended {
        Did::TimedOut { .. } | Did::Stopped => Status::Error,
        _ => Status::Ok,
    };
    let mut did = vec![ended];
    let listed: Vec<String> = (changed.iter().take(20))
        .map(|path| path.display().to_string())
        .collect();
    let listed = listed.join(", ");
    match attributed {
        Attribution::Clean => text.push_str("changed nothing on disk\n"),
        Attribution::Changed(_) => {
            let files = Did::Changed {
                files: u64::try_from(changed.len()).unwrap_or(u64::MAX),
            };
            text.push_str(&format!("{}: {listed}\n", files.words()));
            did.push(files);
        }
        Attribution::Unknown => {
            text.push_str(&format!(
                "{}: the inventory of the work tree was incomplete\n",
                Did::Unknown.words()
            ));
            did.push(Did::Unknown);
        }
        Attribution::Violation => {
            text.push_str(&format!(
                "violation: it changed what it had no right to: {listed}\n"
            ));
            status = Status::Error;
        }
    }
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
