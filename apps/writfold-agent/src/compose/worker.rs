//! Confined Starlark worker subprocess (`--compose-worker`) and host supervisor
//! (#1863, #1864, #1865).
//!
//! The worker runs in an empty bubblewrap sandbox (`contain::empty_worker`)
//! when available, with cleared environment and kernel resource limits
//! (`RLIMIT_AS`, `RLIMIT_FSIZE=0`, `RLIMIT_CORE=0`, `RLIMIT_CPU`). Host and
//! worker exchange single-line JSON messages over stdin/stdout pipes.
use super::bounds::Bounds;
use super::guest::{
    EditRequest, EditResponse, EvalOutcome, LookRequest, LookResponse, eval_script_with_edits,
};
use serde_json::{Value as Json, json};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitCode, Stdio};
#[cfg(test)]
use std::sync::RwLock;
#[cfg(test)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Test hook proving replay never attempts to spawn a compose worker.
#[cfg(test)]
pub static WORKER_DISABLED: AtomicBool = AtomicBool::new(false);
/// Serializes `WORKER_DISABLED` toggling against concurrent compose tests.
#[cfg(test)]
pub static WORKER_TEST_LOCK: RwLock<()> = RwLock::new(());

/// Apply kernel resource limits inside the worker process before running any
/// Starlark code (safe `rustix::process::setrlimit`, zero `unsafe`).
fn apply_worker_rlimits(memory_bytes: u64, timeout_ms: u64) {
    use rustix::process::{Resource, Rlimit, setrlimit};
    if memory_bytes > 0 {
        let limit = Rlimit {
            current: Some(memory_bytes),
            maximum: Some(memory_bytes),
        };
        let _ = setrlimit(Resource::As, limit);
    }
    let zero = Rlimit {
        current: Some(0),
        maximum: Some(0),
    };
    let _ = setrlimit(Resource::Fsize, zero);
    let _ = setrlimit(Resource::Core, zero);
    let cpu_secs = (timeout_ms.div_ceil(1000)).max(5);
    let _ = setrlimit(
        Resource::Cpu,
        Rlimit {
            current: Some(cpu_secs),
            maximum: Some(cpu_secs),
        },
    );
}

fn write_line(out: &mut impl Write, v: &Json) -> io::Result<()> {
    writeln!(out, "{v}")?;
    out.flush()
}

struct IpcChannel {
    reader: BufReader<io::Stdin>,
    writer: BufWriter<io::Stdout>,
}

impl IpcChannel {
    fn round_trip(&mut self, msg: &Json) -> Result<Json, String> {
        write_line(&mut self.writer, msg).map_err(|_| "host disconnected".to_owned())?;
        let mut line = String::new();
        match self.reader.read_line(&mut line) {
            Ok(0) | Err(_) => return Err("host disconnected".to_owned()),
            Ok(_) => {}
        }
        serde_json::from_str(&line).map_err(|why| format!("bad host answer: {why}"))
    }
}

/// Entry point for `--compose-worker`.
pub fn run_worker() -> ExitCode {
    let mut reader = BufReader::new(io::stdin());
    let mut writer = BufWriter::new(io::stdout());
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() || first.trim().is_empty() {
        return ExitCode::FAILURE;
    }
    let req: Json = match serde_json::from_str(&first) {
        Ok(v) => v,
        Err(why) => {
            let _ = write_line(
                &mut writer,
                &json!({"op": "error", "looks": 0, "line": 1, "message": format!("bad worker request: {why}")}),
            );
            return ExitCode::SUCCESS;
        }
    };
    let script = req["script"].as_str().unwrap_or_default().to_owned();
    let bounds = Bounds::from_json(&req["bounds"]);
    apply_worker_rlimits(bounds.worker_memory_bytes, bounds.wall_timeout_ms);
    let ipc = Arc::new(Mutex::new(IpcChannel { reader, writer }));
    let ipc_look_ch = ipc.clone();
    let ipc_edit_ch = ipc;
    let outcome = eval_script_with_edits(
        &script,
        bounds,
        move |look: LookRequest| ipc_look(&ipc_look_ch, look),
        move |edit: EditRequest| ipc_edit(&ipc_edit_ch, edit),
    );
    let mut out = BufWriter::new(io::stdout().lock());
    let final_msg = encode_outcome(outcome);
    let _ = write_line(&mut out, &final_msg);
    ExitCode::SUCCESS
}

fn encode_outcome(outcome: EvalOutcome) -> Json {
    match outcome {
        EvalOutcome::Done {
            looks,
            result,
            result_text,
            steps,
            bytes,
        } => json!({
            "op": "done",
            "looks": looks,
            "result": result,
            "result_text": result_text,
            "steps": steps,
            "bytes": bytes,
        }),
        EvalOutcome::Error {
            looks,
            line,
            message,
        } => json!({
            "op": "error",
            "looks": looks,
            "line": line,
            "message": message,
        }),
        EvalOutcome::Stopped { looks, reason } => json!({
            "op": "stopped",
            "looks": looks,
            "reason": reason,
        }),
    }
}

fn ipc_look(ipc: &Arc<Mutex<IpcChannel>>, look: LookRequest) -> LookResponse {
    let Ok(mut ch) = ipc.lock() else {
        return LookResponse::Stopped("ipc lock poisoned".into());
    };
    let msg = json!({
        "op": "look",
        "line": look.line,
        "tool": look.tool,
        "args": look.args,
    });
    let reply = match ch.round_trip(&msg) {
        Ok(v) => v,
        Err(reason) if reason == "host disconnected" => return LookResponse::Stopped(reason),
        Err(why) => return LookResponse::Error(why),
    };
    if reply["stop"].as_bool() == Some(true) {
        let reason = reply["reason"]
            .as_str()
            .unwrap_or("stopped by host")
            .to_owned();
        return LookResponse::Stopped(reason);
    }
    if reply["ok"].as_bool() == Some(true) {
        let bytes = reply["bytes"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0);
        return LookResponse::Ok {
            value: reply["value"].clone(),
            bytes,
        };
    }
    let err = reply["error"].as_str().unwrap_or("look refused").to_owned();
    LookResponse::Error(err)
}

fn ipc_edit(ipc: &Arc<Mutex<IpcChannel>>, edit: EditRequest) -> EditResponse {
    let Ok(mut ch) = ipc.lock() else {
        return EditResponse::Stopped("ipc lock poisoned".into());
    };
    let msg = json!({
        "op": "edit",
        "line": edit.line,
        "args": edit.args,
    });
    let reply = match ch.round_trip(&msg) {
        Ok(v) => v,
        Err(reason) if reason == "host disconnected" => return EditResponse::Stopped(reason),
        Err(why) => return EditResponse::Error(why),
    };
    if reply["stop"].as_bool() == Some(true) {
        let reason = reply["reason"]
            .as_str()
            .unwrap_or("stopped by host")
            .to_owned();
        return EditResponse::Stopped(reason);
    }
    if reply["ok"].as_bool() == Some(true) {
        let planned = reply["planned"].as_u64().unwrap_or(1);
        return EditResponse::Planned(planned);
    }
    let err = reply["error"].as_str().unwrap_or("edit refused").to_owned();
    EditResponse::Error(err)
}

/// One message emitted by the worker subprocess to the host supervisor.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WorkerMsg {
    Look(LookRequest),
    Edit(EditRequest),
    Done {
        looks: usize,
        result: Json,
        result_text: String,
        steps: u64,
        bytes: usize,
    },
    Error {
        looks: usize,
        line: u32,
        message: String,
    },
    Stopped {
        looks: usize,
        reason: String,
    },
}

/// Host-side handle to one live confined worker subprocess.
pub struct WorkerProcess {
    child: Child,
    stdin: BufWriter<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    confined: bool,
}

fn worker_exe() -> Result<std::path::PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    #[cfg(test)]
    if exe
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with("writfold_agent-"))
        && let Some(target_profile) = exe.parent().and_then(std::path::Path::parent)
    {
        let bin = target_profile.join("writfold-agent");
        if bin.is_file() {
            return Ok(bin);
        }
    }
    Ok(exe)
}

impl WorkerProcess {
    /// Spawn a fresh worker subprocess (confined via bubblewrap when available)
    /// and send it the script and bounds.
    pub fn spawn(script: &str, bounds: Bounds) -> Result<Self, String> {
        #[cfg(test)]
        {
            let _test_guard = WORKER_TEST_LOCK.read().ok();
            if WORKER_DISABLED.load(Ordering::SeqCst) {
                return Err("compose worker spawning is disabled".into());
            }
        }
        let exe = worker_exe()?;
        let args = vec![super::WORKER_FLAG.to_owned()];
        let (mut cmd, confined) = if writfold_runtime::contain::available() {
            (writfold_runtime::contain::empty_worker(&exe, &args), true)
        } else {
            let mut plain = Command::new(&exe);
            plain
                .args(&args)
                .env_clear()
                .env("LANG", "C.UTF-8")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            (plain, false)
        };
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("failed to start compose worker: {e}"))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "compose worker missing stdin".to_owned())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "compose worker missing stdout".to_owned())?;
        let mut proc = Self {
            child,
            stdin: BufWriter::new(stdin),
            stdout: BufReader::new(stdout),
            confined,
        };
        let init = json!({"script": script, "bounds": bounds.to_json()});
        write_line(&mut proc.stdin, &init)
            .map_err(|e| format!("failed to write script to compose worker: {e}"))?;
        Ok(proc)
    }

    /// Whether bubblewrap containment was active for this worker.
    #[cfg(test)]
    pub fn is_confined(&self) -> bool {
        self.confined
    }

    /// Read the next pause or completion from the worker.
    pub fn next_msg(&mut self) -> WorkerMsg {
        let _ = self.confined;
        let mut line = String::new();
        match self.stdout.read_line(&mut line) {
            Ok(0) | Err(_) => {
                return WorkerMsg::Stopped {
                    looks: 0,
                    reason: "worker terminated (memory or resource limit exceeded)".into(),
                };
            }
            Ok(_) => {}
        }
        let Ok(v) = serde_json::from_str::<Json>(&line) else {
            return WorkerMsg::Stopped {
                looks: 0,
                reason: "worker emitted malformed protocol frame".into(),
            };
        };
        decode_worker_msg(&v)
    }

    /// Deliver one host look or edit answer to the paused worker.
    pub fn send_answer(&mut self, msg: &Json) -> Result<(), String> {
        write_line(&mut self.stdin, msg).map_err(|e| format!("worker stdin write: {e}"))
    }

    /// Stop and reap the worker process immediately.
    pub fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn decode_worker_msg(v: &Json) -> WorkerMsg {
    let u = |k: &str| {
        v[k].as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0)
    };
    let line = || {
        v["line"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(1)
    };
    match v["op"].as_str() {
        Some("look") => WorkerMsg::Look(LookRequest {
            line: line(),
            tool: v["tool"].as_str().unwrap_or_default().to_owned(),
            args: v["args"].clone(),
        }),
        Some("edit") => WorkerMsg::Edit(EditRequest {
            line: line(),
            args: v["args"].clone(),
        }),
        Some("done") => WorkerMsg::Done {
            looks: u("looks"),
            result: v["result"].clone(),
            result_text: v["result_text"].as_str().unwrap_or_default().to_owned(),
            steps: v["steps"].as_u64().unwrap_or(0),
            bytes: u("bytes"),
        },
        Some("error") => WorkerMsg::Error {
            looks: u("looks"),
            line: line(),
            message: v["message"].as_str().unwrap_or("script error").to_owned(),
        },
        Some("stopped") => WorkerMsg::Stopped {
            looks: u("looks"),
            reason: v["reason"].as_str().unwrap_or("stopped").to_owned(),
        },
        _ => WorkerMsg::Stopped {
            looks: 0,
            reason: "worker emitted unknown opcode".into(),
        },
    }
}

impl Drop for WorkerProcess {
    fn drop(&mut self) {
        self.stop();
    }
}
