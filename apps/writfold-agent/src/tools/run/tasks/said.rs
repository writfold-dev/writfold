//! What a call about a task asks, and what its result says.
use super::{Host, WAIT, note};
use crate::tools::failed;
use crate::tools::read::bound;
use crate::tools::run::keep::{Drained, HEAD, TAIL};
use writfold_core::native::task::How;
use writfold_harness::event::TaskFact;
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
                None,
            );
        };
        let exit = process.exit;
        let ended = ended.or_else(|| exit.map(|(code, whole)| How::Exit { code, whole }));
        let (new, total) = {
            let log = process.left.log();
            let from = process.read.get(&call.agent).copied().unwrap_or(0);
            (since(&log.drained, from), log.drained.total)
        };
        process.read.insert(call.agent, total);
        // A `stop` and a `wait` that returns the end are the telling.
        if ended.is_some() && what != "read" {
            state.facts.push(TaskFact::Heard { call: call.id, id });
        }
        let now = ended.map_or_else(|| "running".into(), words);
        let body = if new.is_empty() {
            "no new output\n".to_owned()
        } else if new.ends_with('\n') {
            new
        } else {
            format!("{new}\n")
        };
        let coverage = match ended {
            Some(_) => Coverage::Unknown,
            None => Coverage::Partial { left: 0 },
        };
        note(
            format!("{body}task {id}: {now}\n"),
            Status::Ok,
            coverage,
            None,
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
        if ended.is_none() && process.exit.is_none() {
            text.push_str(&format!("\ntask {id}: running\n"));
        }
        // A running task's output is never the whole of anything.
        let coverage = Coverage::Partial { left: 0 };
        let source = format!("{}#L{}", call.subject, lines.first);
        note(text, Status::Ok, coverage, Some(source))
    }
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
}
