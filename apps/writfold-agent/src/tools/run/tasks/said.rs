//! What a call about a task asks, and what its result says.
use super::{Host, WAIT, barred, note};
use crate::tools::failed;
use crate::tools::read::bound;
use crate::tools::run::keep::{Drained, HEAD, TAIL};
use writfold_core::native::task::{How, Refusal};
use writfold_harness::event::{TaskFact, Why};
use writfold_harness::tool::{Call, Coverage, Outcome, Status};

/// The number in `1` or `task:1`.
pub(super) fn number(subject: &str) -> Result<u64, String> {
    let digits = subject.strip_prefix("task:").unwrap_or(subject);
    digits
        .parse()
        .map_err(|_| format!("error: no task is numbered {digits:?}"))
}

/// What a `task` call's arguments ask: `read`, `wait` with its seconds, or
/// `stop`.
fn form(args: &str) -> Result<(&'static str, u64), String> {
    let value: serde_json::Value = serde_json::from_str(args)
        .map_err(|why| format!("error: the arguments are not JSON: {why}"))?;
    let seconds = match value.get("seconds").filter(|value| !value.is_null()) {
        None => WAIT,
        Some(value) => value
            .as_u64()
            .ok_or("error: \"seconds\" must be a whole number")?,
    };
    match value["do"].as_str() {
        Some("read") => Ok(("read", 0)),
        Some("wait") => Ok(("wait", seconds)),
        Some("stop") => Ok(("stop", 0)),
        _ => Err("error: \"do\" is `read`, `wait` or `stop`".into()),
    }
}

/// The task a `task` call names, and whether it ends it.
pub(super) fn asked(subject: &str, args: &str) -> Result<(u64, bool), String> {
    let (what, _) = form(args)?;
    Ok((number(subject)?, what == "stop"))
}

pub(super) fn started(id: u64, command: &str, writable: &[String], network: bool) -> String {
    let writable = match writable {
        [] => "nothing".to_owned(),
        folders => {
            let folders: Vec<String> = folders.iter().map(|one| format!("{one}/")).collect();
            format!("{} (ignored by Git)", folders.join(", "))
        }
    };
    format!(
        "started: task {id} · {command}\nbound: the work tree read-only · writable: {writable} · network: {}\nread its output: task {{\"id\": {id}, \"do\": \"read\"}} · stop it: task {{\"id\": {id}, \"do\": \"stop\"}}\n",
        if network { "yes" } else { "no" }
    )
}

/// How an ended task ended.
fn words(how: How) -> String {
    match how {
        How::Exit { code, whole } => {
            let cut = if whole {
                ""
            } else {
                ", its output not read to the end"
            };
            format!("exit {code}{cut}")
        }
        How::Stopped(_) => "stopped".into(),
        How::Limit => "stopped: its time was up".into(),
        How::OwnerEnded => "stopped: its agent ended".into(),
        How::SessionEnded => "stopped: the session ended".into(),
        How::Lost => "lost: the session stopped while it ran".into(),
        How::NotStarted => "not started".into(),
    }
}

/// What a refused call is told.
fn refused(why: Why) -> String {
    match why {
        Why::NoSuchTask => "error: there is no task of that number".into(),
        Why::NotYours => "error: that task is not yours: an agent reads and stops its own tasks and its descendants'".into(),
        Why::Start(why) => match why {
            Refusal::Run(barred) => barred::said(barred),
            Refusal::Outside => "not started: a task never leaves the sandbox\nnext: run it in the foreground".into(),
            Refusal::Writes => "not started: a task writes only folders Git ignores, and this call names one to write\nnext: run it in the foreground".into(),
            Refusal::OwnerEnded | Refusal::SessionEnded => "not started: no task starts in a session or an agent that has ended".into(),
            Refusal::SessionFull | Refusal::AgentFull => FULL.into(),
            Refusal::NoNumber => "not started: there is no task number left".into(),
        },
    }
}

const FULL: &str = "not started: the most tasks that run at once are running";

/// The trailer's name for a result about task `id`.
pub(super) fn named(id: u64, ended: Option<How>) -> String {
    let state = if ended.is_some() { "ended" } else { "running" };
    format!("task={id} state={state}")
}

/// What was written from byte `from` on, bounded as a command's output is.
fn since(drained: &Drained, from: usize) -> String {
    let new = drained.total.saturating_sub(from);
    let tail_at = drained.total.saturating_sub(drained.last.len());
    let tail = |from: usize| -> Vec<u8> {
        let skip = from.saturating_sub(tail_at);
        drained.last.iter().copied().skip(skip).collect()
    };
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    if new <= HEAD + TAIL && drained.total <= drained.first.len() {
        return text(drained.first.get(from..).unwrap_or(&[]));
    }
    if from >= tail_at && new <= HEAD + TAIL {
        return text(&tail(from));
    }
    let head = drained.first.get(from..).unwrap_or(&[]);
    let head = head.get(..head.len().min(HEAD)).unwrap_or(&[]);
    let tail = tail(from.saturating_add(head.len()));
    let hidden = new.saturating_sub(head.len() + tail.len());
    format!(
        "{}\n[{hidden} bytes left out here]\n{}",
        text(head),
        text(&tail)
    )
}

impl Host {
    /// A refusal; one past a limit names the tasks that run.
    pub(super) fn refused(&self, why: Why) -> String {
        let mut said = refused(why);
        if said == FULL {
            for (id, process) in &self.state().processes {
                if process.exit.is_none() && !process.left.log().is_closed() {
                    said.push_str(&format!("\ntask {id}: {}", process.command));
                }
            }
            said.push_str("\nnext: stop one with `task`, or wait for one to end");
        }
        said
    }

    /// Answer a `task` call or a `read task:N`.
    pub(super) fn shown(
        &self,
        call: &Call,
        id: u64,
        (ended, unstarted): (Option<How>, Option<String>),
    ) -> Outcome {
        if let Some(why) = unstarted {
            return failed(format!("task {id} never ran: not started: {why}"));
        }
        if call.tool == "read" {
            return self.lines(call, id, ended);
        }
        let (what, seconds) = match form(&call.args) {
            Ok(form) => form,
            Err(why) => return failed(why),
        };
        if what == "wait" && ended.is_none() {
            self.wait(call, id, seconds);
        }
        let mut state = self.state();
        let Some(process) = state.processes.get_mut(&id) else {
            let state = ended.map_or_else(|| "its output is gone".into(), words);
            return note(
                format!("task {id}: {state}\n"),
                Status::Ok,
                Coverage::Unknown,
                Some(named(id, ended)),
            );
        };
        let exit = process.exit;
        let ended = ended.or_else(|| exit.map(|(code, whole)| How::Exit { code, whole }));
        let (from, read) = process.read.get(&call.agent).copied().unwrap_or((0, 0));
        let (new, total, newlines) = {
            let log = process.left.log();
            (since(&log.drained, from), log.drained.total, log.lines)
        };
        process.read.insert(call.agent, (total, newlines));
        // A `stop` and a `wait` that returns the end are the telling.
        if ended.is_some() && what != "read" {
            state.facts.push(TaskFact::Heard { call: call.id, id });
        }
        // Nothing of a running task is whole, nor of one that was cut off
        // or of a read that leaves bytes out.
        let shown_whole = total.saturating_sub(from) <= HEAD + TAIL;
        let coverage = match ended {
            Some(How::Exit { whole: true, .. }) if shown_whole => Coverage::Whole,
            Some(_) | None => Coverage::Partial { left: 0 },
        };
        let status = status(id, ended, covered(read, newlines, &new));
        let body = if new.is_empty() {
            "no new output\n".to_owned()
        } else if new.ends_with('\n') {
            new
        } else {
            format!("{new}\n")
        };
        note(
            format!("{body}{status}"),
            Status::Ok,
            coverage,
            Some(named(id, ended)),
        )
    }

    /// Lines of what was kept of a task's output.
    fn lines(&self, call: &Call, id: u64, ended: Option<How>) -> Outcome {
        let state = self.state();
        let Some(process) = state.processes.get(&id) else {
            return failed(format!("task {id}: its output is gone"));
        };
        let bytes = process.left.log().drained.first.clone();
        let (range, plain) = bound::form(&call.args);
        let total =
            u64::try_from(bytes.split_inclusive(|byte| *byte == b'\n').count()).unwrap_or(u64::MAX);
        if let Some(why) = bound::misfit(&call.subject, range, total) {
            return failed(why);
        }
        let (wanted, lines) = match bound::select(&bytes, &call.subject, range) {
            Ok(selected) => selected,
            Err(why) => return failed(why),
        };
        let slice = bytes.get(wanted.begin..wanted.end).unwrap_or(&[]);
        let mut text = String::from_utf8_lossy(slice).into_owned();
        if !plain {
            text = bound::gutter(&text, lines.first);
        }
        if !text.ends_with('\n') {
            text.push('\n');
        }
        let ended = ended.or_else(|| (process.exit).map(|(code, whole)| How::Exit { code, whole }));
        let last = (lines.first)
            .saturating_add(lines.returned)
            .saturating_sub(1)
            .max(lines.first);
        text.push_str(&status(id, ended, Some((lines.first, last))));
        // What was kept is never known to be all that was written.
        let coverage = Coverage::Partial { left: 0 };
        note(text, Status::Ok, coverage, Some(named(id, ended)))
    }
}

/// The lines a `read` covers: from the first it had not seen whole.
fn covered(read: u64, newlines: u64, new: &str) -> Option<(u64, u64)> {
    if new.is_empty() {
        return None;
    }
    let unended = u64::from(!new.ends_with('\n'));
    Some((read.saturating_add(1), newlines.saturating_add(unended)))
}

/// A result's last line: the task, how it stands, and the lines shown.
fn status(id: u64, ended: Option<How>, lines: Option<(u64, u64)>) -> String {
    let now = ended.map_or_else(|| "running".into(), words);
    let lines = match lines {
        None => String::new(),
        Some((first, last)) if first >= last => format!(" · line {first}"),
        Some((first, last)) => format!(" · lines {first}-{last}"),
    };
    format!("task {id}: {now}{lines}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_new_is_shown_once_and_bounded() {
        let mut drained = Drained::default();
        drained.push(b"one\ntwo\n");
        assert_eq!(since(&drained, 0), "one\ntwo\n");
        assert_eq!(since(&drained, 4), "two\n");
        assert_eq!(since(&drained, 8), "");
        let long = vec![b'x'; 3 * (HEAD + TAIL)];
        drained.push(&long);
        let shown = since(&drained, 4);
        assert!(shown.starts_with("two\n") && shown.contains("bytes left out"));
        assert!(shown.len() < HEAD + TAIL + 100, "{}", shown.len());
        let from = drained.total - 3;
        assert_eq!(since(&drained, from), "xxx");
    }

    #[test]
    fn a_read_says_the_lines_it_covers_and_reads_a_part_line_again() {
        assert_eq!(covered(0, 2, "one\ntwo\n"), Some((1, 2)));
        assert_eq!(covered(2, 2, "three, not ended"), Some((3, 3)));
        assert_eq!(covered(2, 3, " yet\n"), Some((3, 3)));
        assert_eq!(covered(3, 3, ""), None);
        assert_eq!(
            status(1, None, Some((1, 2))),
            "task 1: running · lines 1-2\n"
        );
    }
}
