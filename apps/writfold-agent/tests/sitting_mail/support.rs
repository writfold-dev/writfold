//! Shared helpers for the 14 sitting-mail stress cases (#1083).
#![allow(
    dead_code,
    reason = "shared test helpers used across sitting_mail test submodules"
)]
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use writfold_runtime::testdir::Dir;

pub type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

pub const KEY: &str = "sk-test-SITTING-MAIL-0123456789";

/// Number of iterations for stress cases (cases 2, 4, 5, 6); override with
/// `WRITFOLD_STRESS_ITERS=100` in the slow lane.
pub fn stress_iters(default: usize) -> usize {
    std::env::var("WRITFOLD_STRESS_ITERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|&n| n > 0)
        .unwrap_or(default)
}

pub fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

pub fn git(dir: &Path, args: &[&str]) -> TestResult {
    let status = writfold_runtime::testdir::command("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.email=t@example.invalid", "-c", "user.name=t"])
        .args(args)
        .status()?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| format!("git {args:?} failed").into())
}

pub fn world(name: &str) -> TestResult<(Dir, PathBuf, String)> {
    let dir = Dir::new(&format!("smail-{name}"))?;
    std::fs::create_dir_all(dir.join("tmp"))?;
    let kb = dir.join("kb");
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    put(&kb.join("src/config.rs"), "pub const N: u64 = 1;\n")?;
    git(&kb, &["init", "-q"])?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "fixture"])?;
    let kb = std::fs::canonicalize(&kb)?;
    let args: Vec<String> = [
        "checkpoint",
        "--new-run",
        "--project",
        "demo",
        "--task",
        "mail",
        "--note",
        "start",
    ]
    .iter()
    .map(|a| (*a).to_owned())
    .collect();
    let out = writfold_app::kb::main(&args, kb.clone());
    let run = out
        .stdout
        .split_whitespace()
        .nth(1)
        .filter(|id| id.starts_with("run-"))
        .ok_or(format!("no run: {}{}", out.stdout, out.stderr))?
        .to_owned();
    Ok((dir, kb, run))
}

/// Build an SSE stream that asks `main` to run a contained shell command.
pub fn sse_run(call_id: &str, command: &str, write: bool) -> String {
    let args = json!({"command": command, "write": write}).to_string();
    let args_escaped = serde_json::to_string(&args).unwrap_or_default();
    format!(
        "event: response.created\n\
         data: {{\"type\":\"response.created\",\"response\":{{\"id\":\"resp_{call_id}\",\"status\":\"in_progress\"}}}}\n\n\
         event: response.output_item.added\n\
         data: {{\"type\":\"response.output_item.added\",\"output_index\":0,\"item\":{{\"type\":\"function_call\",\"id\":\"fc_{call_id}\",\"call_id\":\"{call_id}\",\"name\":\"run\",\"arguments\":\"\"}}}}\n\n\
         event: response.function_call_arguments.done\n\
         data: {{\"type\":\"response.function_call_arguments.done\",\"item_id\":\"fc_{call_id}\",\"output_index\":0,\"arguments\":{args_escaped}}}\n\n\
         event: response.output_item.done\n\
         data: {{\"type\":\"response.output_item.done\",\"output_index\":0,\"item\":{{\"type\":\"function_call\",\"id\":\"fc_{call_id}\",\"call_id\":\"{call_id}\",\"name\":\"run\",\"arguments\":{args_escaped}}}}}\n\n\
         event: response.completed\n\
         data: {{\"type\":\"response.completed\",\"response\":{{\"id\":\"resp_{call_id}\",\"status\":\"completed\",\"usage\":{{\"input_tokens\":100,\"output_tokens\":20,\"total_tokens\":120}}}}}}\n\n"
    )
}

/// Build an SSE stream that settles the turn with `text`.
pub fn sse_text(text: &str) -> String {
    let escaped = serde_json::to_string(text).unwrap_or_default();
    format!(
        "event: response.created\n\
         data: {{\"type\":\"response.created\",\"response\":{{\"id\":\"resp_done\",\"status\":\"in_progress\"}}}}\n\n\
         event: response.output_item.added\n\
         data: {{\"type\":\"response.output_item.added\",\"output_index\":0,\"item\":{{\"type\":\"message\",\"id\":\"msg_1\",\"role\":\"assistant\",\"content\":[]}}}}\n\n\
         event: response.output_text.delta\n\
         data: {{\"type\":\"response.output_text.delta\",\"output_index\":0,\"delta\":{escaped}}}\n\n\
         event: response.output_text.done\n\
         data: {{\"type\":\"response.output_text.done\",\"output_index\":0,\"text\":{escaped}}}\n\n\
         event: response.completed\n\
         data: {{\"type\":\"response.completed\",\"response\":{{\"id\":\"resp_done\",\"status\":\"completed\",\"usage\":{{\"input_tokens\":110,\"output_tokens\":15,\"total_tokens\":125}}}}}}\n\n"
    )
}

/// A simple release latch so tests can synchronize with a loopback HTTP reply.
#[derive(Clone, Default)]
pub struct Gate(Arc<(Mutex<bool>, Condvar)>);

impl Gate {
    pub fn open(&self) {
        let (lock, cvar) = &*self.0;
        if let Ok(mut ready) = lock.lock() {
            *ready = true;
            cvar.notify_all();
        }
    }

    pub fn wait(&self, max: Duration) {
        let (lock, cvar) = &*self.0;
        if let Ok(mut ready) = lock.lock() {
            let start = Instant::now();
            while !*ready {
                let left = max.saturating_sub(start.elapsed());
                if left.is_zero() {
                    break;
                }
                let Ok((guard, _)) = cvar.wait_timeout(ready, left) else {
                    break;
                };
                ready = guard;
            }
        }
    }
}

pub struct Step {
    pub body: String,
    pub gate: Option<Gate>,
}

impl Step {
    pub fn now(body: String) -> Self {
        Self { body, gate: None }
    }

    pub fn gated(body: String, gate: Gate) -> Self {
        Self {
            body,
            gate: Some(gate),
        }
    }
}

fn complete(raw: &[u8]) -> bool {
    let text = String::from_utf8_lossy(raw);
    let Some((head, body)) = text.split_once("\r\n\r\n") else {
        return false;
    };
    let want = head
        .lines()
        .find_map(|line| {
            line.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .map(|n| n.trim().parse::<usize>().unwrap_or(0))
        })
        .unwrap_or(0);
    body.len() >= want
}

pub struct Loopback {
    pub base: String,
    pub requests: Arc<Mutex<Vec<String>>>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Loopback {
    pub fn start(steps: Vec<Step>) -> TestResult<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let base = format!("http://{}", listener.local_addr()?);
        let requests: Arc<Mutex<Vec<String>>> = Arc::default();
        let log = Arc::clone(&requests);
        let handle = std::thread::spawn(move || {
            for step in steps {
                let Ok((mut socket, _)) = listener.accept() else {
                    return;
                };
                let mut raw = Vec::new();
                let mut chunk = [0u8; 4096];
                while let Ok(n) = socket.read(&mut chunk) {
                    raw.extend_from_slice(&chunk[..n]);
                    if n == 0 || complete(&raw) {
                        break;
                    }
                }
                let body = String::from_utf8_lossy(&raw)
                    .split("\r\n\r\n")
                    .nth(1)
                    .unwrap_or("")
                    .to_owned();
                if let Ok(mut guard) = log.lock() {
                    guard.push(body);
                }
                if let Some(gate) = step.gate {
                    gate.wait(Duration::from_secs(10));
                }
                let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
                let _ = socket.write_all(head.as_bytes());
                let _ = socket.write_all(step.body.as_bytes());
            }
        });
        Ok(Self {
            base,
            requests,
            handle: Some(handle),
        })
    }

    pub fn recorded(&self) -> Vec<String> {
        self.requests.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

impl Drop for Loopback {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            // Only join if already done; tests that stop/kill early leave unused steps.
            if handle.is_finished() {
                let _ = handle.join();
            }
        }
    }
}

pub fn base_cmd(kb: &Path) -> Command {
    let mut cmd = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"));
    cmd.env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(kb)
        .env("XDG_CONFIG_HOME", "/nonexistent/writfold-test-config")
        .env("XDG_STATE_HOME", kb.with_file_name("state"));
    cmd
}

pub fn spawn_sitting(
    kb: &Path,
    run: &str,
    session: &str,
    base: &str,
    prompt: &str,
    extra: &[&str],
) -> TestResult<Child> {
    let mut cmd = base_cmd(kb);
    cmd.arg("--kb")
        .arg(kb)
        .args(["--run", run, "--session", session, "--model", "openai"])
        .args(["--prompt", prompt])
        .args(extra)
        .env("OPENAI_BASE_URL", base)
        .env("OPENAI_API_KEY", KEY)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    Ok(cmd.spawn()?)
}

pub fn run_verb(kb: &Path, args: &[&str], stdin_bytes: Option<&[u8]>) -> TestResult<(String, i32)> {
    let mut cmd = base_cmd(kb);
    cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    if stdin_bytes.is_some() {
        cmd.stdin(Stdio::piped());
    }
    let mut child = cmd.spawn()?;
    if let Some(bytes) = stdin_bytes
        && let Some(mut stdin) = child.stdin.take()
    {
        let _ = stdin.write_all(bytes);
    }
    let out = child.wait_with_output()?;
    Ok(collect_output(out))
}

pub fn collect_output(out: Output) -> (String, i32) {
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (text, out.status.code().unwrap_or(-1))
}

pub fn journal_path(kb: &Path, session: &str) -> PathBuf {
    kb.join(".git/writfold/journal")
        .join(format!("session-{session}.jsonl"))
}

pub fn inbox_path(kb: &Path, session: &str) -> PathBuf {
    kb.join(".git/writfold/journal")
        .join(format!("session-{session}.inbox.jsonl"))
}

pub fn draft_path(kb: &Path, session: &str) -> PathBuf {
    kb.join(".git/writfold/drafts")
        .join(format!("{session}.json"))
}

/// Append one raw `writfold-inbox/1` mail line directly (atomic `O_APPEND`).
pub fn append_mail(inbox: &Path, id: &str, text: &str) -> TestResult {
    let line = json!({
        "schema": "writfold-inbox/1",
        "kind": "mail",
        "id": id,
        "to": "main",
        "text": text,
    })
    .to_string();
    let mut bytes = Vec::with_capacity(line.len() + 2);
    bytes.push(b'\n');
    bytes.extend_from_slice(line.as_bytes());
    bytes.push(b'\n');
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(inbox)?;
    file.write_all(&bytes)?;
    Ok(())
}

/// Wait until `pred()` returns true or timeout expires.
pub fn wait_until(timeout: Duration, mut pred: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if pred() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    pred()
}

/// Read all `fate` objects from the session journal.
pub fn read_fates(journal: &Path) -> TestResult<Vec<(String, String, Option<String>)>> {
    let text = std::fs::read_to_string(journal)?;
    let mut out = Vec::new();
    for line in text.lines() {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if let Some(fate) = value.get("fate") {
            let id = fate["id"].as_str().unwrap_or("").to_owned();
            let outcome = fate["fate"].as_str().unwrap_or("").to_owned();
            let reason = fate["reason"].as_str().map(str::to_owned);
            out.push((id, outcome, reason));
        }
    }
    Ok(out)
}

pub fn signal_pid(pid: u32, sig: &str) -> TestResult {
    let status = writfold_runtime::testdir::command("kill")
        .args([sig, &pid.to_string()])
        .status()?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| format!("kill {sig} {pid} failed").into())
}
