//! `task` tool (`{"id", "do": "read" | "wait" | "stop", "until"?: "end" | "line", "timeout_s"?: n}`)
//! and background-task helpers (#989).
pub mod manager;
pub use manager::TaskManager;

use super::failed;
use std::time::Duration;
use writfold_core::native::task::{FOLDERS, State, Stopper};
use writfold_harness::claim::Claims;
use writfold_harness::event::how_words;
use writfold_harness::id::AgentId;
use writfold_harness::tool::{Allowed, Call, Coverage, Kind, Outcome, Receipt, Status, Tool};
use writfold_harness::wants::{Act, Places, Want, Wants};

/// Default wait duration when `timeout_s` is omitted from `task wait`.
const DEFAULT_WAIT_S: u64 = 60;
const MAX_WAIT_S: u64 = 3600;

/// Parsed arguments of one `task` call.
#[derive(Debug, Eq, PartialEq)]
pub enum Action {
    Read {
        id: u64,
    },
    Wait {
        id: u64,
        until_end: bool,
        timeout: Duration,
    },
    Stop {
        id: u64,
    },
}

/// Parse `task:7` from a `read` subject (#989).
pub fn task_of(subject: &str) -> Option<u64> {
    let rest = subject.strip_prefix("task:")?;
    rest.parse().ok()
}

pub fn parse_action(args: &str) -> Result<Action, String> {
    let v: serde_json::Value =
        serde_json::from_str(args).map_err(|e| format!("error: invalid task arguments: {e}"))?;
    let obj = v
        .as_object()
        .ok_or("error: task arguments must be a JSON object")?;
    let id = obj
        .get("id")
        .and_then(serde_json::Value::as_u64)
        .filter(|&id| id >= 1)
        .ok_or("error: \"id\" must be a positive task number")?;
    let verb = obj
        .get("do")
        .and_then(serde_json::Value::as_str)
        .ok_or("error: \"do\" must be \"read\", \"wait\", or \"stop\"")?;
    match verb {
        "read" => Ok(Action::Read { id }),
        "stop" => Ok(Action::Stop { id }),
        "wait" => {
            let until_end = match obj.get("until").and_then(serde_json::Value::as_str) {
                None | Some("line") => false,
                Some("end") => true,
                Some(other) => {
                    return Err(format!(
                        "error: \"until\" must be \"end\" or \"line\", not {other:?}"
                    ));
                }
            };
            let secs = obj
                .get("timeout_s")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(DEFAULT_WAIT_S)
                .clamp(1, MAX_WAIT_S);
            Ok(Action::Wait {
                id,
                until_end,
                timeout: Duration::from_secs(secs),
            })
        }
        other => Err(format!(
            "error: \"do\" must be \"read\", \"wait\", or \"stop\", not {other:?}"
        )),
    }
}

/// Model-callable `task` tool backed by [`TaskManager`].
pub struct TaskTool {
    pub manager: TaskManager,
}

impl Tool for TaskTool {
    fn name(&self) -> &'static str {
        "task"
    }

    fn kind(&self) -> Kind {
        Kind::Shell
    }

    fn effects(
        &self,
        _agent: AgentId,
        _call: &Call,
        _places: &dyn Places,
    ) -> Result<Wants, String> {
        Ok(Wants::one(Act::Read))
    }

    fn run(&self, call: &Call, claims: &Claims<'_>, _progress: &mut dyn FnMut(&str)) -> Outcome {
        if let Err(why) = claims.act(Want::tree(Act::Read)) {
            return failed(why);
        }
        let action = match parse_action(&call.args) {
            Ok(action) => action,
            Err(why) => return failed(why),
        };
        match action {
            Action::Read { id } => format_read(id, self.manager.read_new(id)),
            Action::Wait {
                id,
                until_end,
                timeout,
            } => format_read(id, self.manager.wait(id, until_end, timeout)),
            Action::Stop { id } => {
                let by = Stopper::Agent(u64::from(call.agent.0));
                match self.manager.stop(id, by) {
                    Ok(text) => ok_outcome(id, text, Coverage::Whole),
                    Err(why) => failed(why),
                }
            }
        }
    }
}

fn format_read(id: u64, res: Result<(String, State, bool), String>) -> Outcome {
    let (body, state, more) = match res {
        Ok(ok) => ok,
        Err(why) => return failed(why),
    };
    let status = match state {
        State::Running => "running".to_owned(),
        State::Ended(how) => how_words(how),
    };
    let mut text = format!("task {id} ({status})\n");
    if body.is_empty() {
        text.push_str("(no new output)\n");
    } else {
        text.push_str(&body);
        if !body.ends_with('\n') {
            text.push('\n');
        }
    }
    if more {
        text.push_str(&format!("# more output available: read task:{id}\n"));
    }
    let cov = match state {
        State::Running => Coverage::Unknown,
        State::Ended(_) if more => Coverage::Partial { left: 1 },
        State::Ended(_) => Coverage::Whole,
    };
    ok_outcome(id, text, cov)
}

fn ok_outcome(id: u64, text: String, coverage: Coverage) -> Outcome {
    Outcome {
        did: Vec::new(),
        status: Status::Ok,
        text,
        receipt: Receipt {
            record: None,
            source: Some(format!("task:{id}")),
            coverage,
            lines: None,
        },
    }
}

/// Launch a `run` call with `"background": true` (#989): enforces read-only
/// work tree with up to 16 top-level ignored folders writable when contained,
/// refuses `outside` outside `open` mode, and refuses `wake` from children.
pub(crate) fn launch_background(
    mgr: &TaskManager,
    call: &Call,
    want: &super::run::args::Asked,
    (open, write, network): (bool, bool, bool),
    (tree, kb, program): (
        &std::path::Path,
        &std::path::Path,
        super::run::sandbox::Program<'_>,
    ),
    (more, roots): (&super::run::sandbox::Folders, &crate::roots::Roots),
    (session, hours, allowed): (&str, u64, &Allowed),
) -> Outcome {
    if want.wake && call.agent != AgentId::MAIN {
        return failed(
            "error: \"wake\": true is only allowed for the main agent\nnext: start the task without \"wake\" or wait on it with `task`"
                .into(),
        );
    }
    if want.outside && !open {
        return failed(
            "error: a background task cannot run with \"outside\": true outside `open` mode\nnext: pass the sign-in folder in \"read\", pass credentials via `[run] env`, or run in the foreground with \"timeout_s\""
                .into(),
        );
    }
    if !more.write.is_empty() {
        return failed(
            "error: a background task cannot write named folders outside the work tree\nnext: run the command in the foreground or write inside a Git-ignored folder"
                .into(),
        );
    }
    let writable_ignored: Vec<std::path::PathBuf> = if !open && write {
        super::ignored::folders(tree, kb)
            .unwrap_or_default()
            .into_iter()
            .filter(|p| p.components().count() == 1)
            .take(FOLDERS)
            .map(|rel| tree.join(rel))
            .collect()
    } else {
        Vec::new()
    };
    let cmd = if open {
        super::run::sandbox::open(tree, kb, program, session)
    } else {
        super::run::sandbox::command_task(
            tree,
            kb,
            program,
            network,
            (more, roots, &writable_ignored),
            session,
        )
    };
    let why = want.why.clone().unwrap_or_default();
    let attended = !allowed.open || call.agent == AgentId::MAIN;
    match mgr.spawn(
        call.agent,
        cmd,
        (call.subject.clone(), why.clone()),
        (want.wake, attended, hours),
    ) {
        Ok(id) => {
            let mut text = format!("started task {id}: `{}`\n", call.subject);
            if !why.is_empty() {
                text.push_str(&format!("why: {why}\n"));
            }
            if want.wake {
                text.push_str("wake: will wake the main agent when it ends\n");
            }
            if !writable_ignored.is_empty() {
                let names: Vec<String> = writable_ignored
                    .iter()
                    .filter_map(|p| p.strip_prefix(tree).ok())
                    .map(|p| p.display().to_string())
                    .collect();
                text.push_str(&format!("writable ignored folders: {}\n", names.join(", ")));
            }
            text.push_str(&format!(
                "next: use `task` with {{\"id\": {id}, \"do\": \"read\"|\"wait\"|\"stop\"}} or `read task:{id}`\n"
            ));
            ok_outcome(id, text, Coverage::Whole)
        }
        Err(why) => failed(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn background_task_streams_reads_waits_until_end_and_stops_cleanly() -> Result<(), String> {
        let mgr = TaskManager::default();
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "echo first; sleep 0.15; echo second"]);
        let id = mgr.spawn(
            writfold_harness::id::AgentId::MAIN,
            cmd,
            ("echo".into(), "test output".into()),
            (true, true, 1),
        )?;
        // `until_end: true` waits for process exit, not just the first line.
        let (out, state, _) = mgr.wait(id, true, Duration::from_secs(5))?;
        assert!(
            matches!(
                state,
                State::Ended(writfold_core::native::task::How::Exit { code: 0, .. })
            ),
            "{state:?}"
        );
        assert!(out.contains("first") && out.contains("second"), "{out:?}");

        // Long-running process group is stopped cleanly by `stop`.
        let mut sleep_cmd = Command::new("sh");
        sleep_cmd.args(["-c", "sleep 60"]);
        let id2 = mgr.spawn(
            writfold_harness::id::AgentId::MAIN,
            sleep_cmd,
            ("sleep 60".into(), "stop test".into()),
            (false, true, 1),
        )?;
        let msg = mgr.stop(id2, Stopper::Operator)?;
        assert!(msg.contains("stopped task"), "{msg}");
        let snap = mgr.snapshot(id2).ok_or("missing snapshot")?;
        assert!(matches!(
            snap.task.state,
            State::Ended(writfold_core::native::task::How::Stopped(Stopper::Operator))
        ));
        Ok(())
    }
}
