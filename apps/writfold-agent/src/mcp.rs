//! The host's MCP client for publishing (#469). A route of `guard.toml` that
//! names an MCP tool (`mcp__SERVER__TOOL`, `field=KEY`) is sent by the host:
//! it starts the operator's server for `SERVER`, makes one `tools/call`
//! whose input is the candidate's exact bytes under `KEY`, and stops it.
//!
//! The server is named only in the operator's own `~/.config/writfold/
//! harness.toml`, as `[mcp.SERVER]` with `command = [...]` and an optional
//! `env = [...]`; a project file that names one is refused at session start.
//! Stdio only. The server starts with an empty environment plus the
//! variables `env` names, in the work tree, with the operator's network and
//! files (publishing needs them): the permission box says so. A reply is
//! read within a time limit and a size cap; the server is killed after the
//! call whatever happened. The values of `env` are never read into a
//! message, a journal line or an error.
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// One server of the operator's file.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Server {
    pub name: String,
    pub command: Vec<String>,
    /// The variables the server is given, by name.
    pub env: Vec<String>,
    /// The line of its table, for a refusal.
    pub line: usize,
}

impl Server {
    pub fn named(name: &str, line: usize) -> Server {
        Server {
            name: name.to_owned(),
            line,
            ..Server::default()
        }
    }

    pub fn set(&mut self, key: &str, items: Vec<String>) {
        match key {
            "command" => self.command = items,
            _ => self.env = items,
        }
    }
}

/// The limits of one call.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// The whole call, from start to the reply.
    pub wait: Duration,
    /// What the server may write to us in all, in bytes.
    pub cap: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            wait: Duration::from_secs(60),
            cap: 64 * 1024,
        }
    }
}

/// The server and tool of a route name `mcp__SERVER__TOOL`.
pub fn split(route: &str) -> Option<(&str, &str)> {
    let (server, tool) = route.strip_prefix("mcp__")?.split_once("__")?;
    (!server.is_empty() && !tool.is_empty()).then_some((server, tool))
}

/// What the reader thread hands over.
enum Heard {
    Line(String),
    Over,
    Closed,
}

fn start(
    server: &Server,
    cwd: &std::path::Path,
) -> Result<
    (
        Child,
        rustix::process::Pid,
        writfold_runtime::process::Watcher,
    ),
    String,
> {
    let (program, args) = server
        .command
        .split_first()
        .ok_or_else(|| format!("MCP server {} has no command", server.name))?;
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for name in &server.env {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    writfold_runtime::process::spawn_group(&mut command)
        .map_err(|e| format!("MCP server {} could not start: {e}", server.name))
}

fn reader(out: std::process::ChildStdout, cap: usize) -> mpsc::Receiver<Heard> {
    let (send, heard) = mpsc::channel();
    writfold_runtime::threads::spawn(move || {
        let mut lines = BufReader::new(out);
        let mut total = 0_usize;
        loop {
            let mut line = String::new();
            let got = lines.by_ref().take((cap + 1) as u64).read_line(&mut line);
            let message = match got {
                Ok(0) | Err(_) => Heard::Closed,
                Ok(n) => {
                    total = total.saturating_add(n);
                    if total > cap {
                        Heard::Over
                    } else {
                        Heard::Line(line)
                    }
                }
            };
            let last = !matches!(message, Heard::Line(_));
            if send.send(message).is_err() || last {
                return;
            }
        }
    });
    heard
}

/// The next reply with this `id`: notifications and server requests in
/// between are skipped.
fn reply(heard: &mpsc::Receiver<Heard>, id: u64, until: Instant) -> Result<Value, String> {
    loop {
        let left = until.saturating_duration_since(Instant::now());
        match heard.recv_timeout(left) {
            Err(_) => return Err("it did not answer in time".to_owned()),
            Ok(Heard::Closed) => return Err("it exited before it answered".to_owned()),
            Ok(Heard::Over) => return Err("its output went over the cap".to_owned()),
            Ok(Heard::Line(line)) => {
                let Ok(value) = serde_json::from_str::<Value>(line.trim()) else {
                    continue;
                };
                if value.get("id") == Some(&json!(id)) && value.get("method").is_none() {
                    return Ok(value);
                }
            }
        }
    }
}

fn send(child: &mut Child, value: &Value) -> Result<(), String> {
    let stdin = child.stdin.as_mut().ok_or("its input is closed")?;
    writeln!(stdin, "{value}")
        .and_then(|()| stdin.flush())
        .map_err(|e| match e.kind() {
            // The server is gone: the same fact as hearing it close, whichever
            // the host notices first.
            std::io::ErrorKind::BrokenPipe => "it exited before it answered".to_owned(),
            _ => format!("it could not be written to: {e}"),
        })
}

/// The text of a `tools/call` result, and whether the tool said it failed.
fn said(result: &Value) -> (String, bool) {
    let text: Vec<&str> = result["content"]
        .as_array()
        .map(|items| items.iter().filter_map(|i| i["text"].as_str()).collect())
        .unwrap_or_default();
    (text.join("\n"), result["isError"].as_bool() == Some(true))
}

fn converse(
    child: &mut Child,
    heard: &mpsc::Receiver<Heard>,
    (tool, field, body): (&str, &str, &str),
    until: Instant,
) -> Result<String, String> {
    send(
        child,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "writfold-agent", "version": "0"},
        }}),
    )?;
    let init = reply(heard, 1, until)?;
    if init.get("error").is_some() {
        return Err("it refused to initialize".to_owned());
    }
    send(
        child,
        &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    )?;
    send(
        child,
        &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
            "name": tool,
            "arguments": {field: body},
        }}),
    )?;
    let called = reply(heard, 2, until)?;
    if let Some(error) = called.get("error") {
        let why = error["message"].as_str().unwrap_or("an error");
        return Err(format!("it answered with an error: {why}"));
    }
    let (text, failed) = said(&called["result"]);
    if failed {
        return Err(format!("the tool reported a failure: {text}"));
    }
    Ok(text)
}

/// Call `tool` of `server` with `body` under `field`, in `cwd`; the tool's
/// own text. `Err` names the server and why, and means nothing was sent that
/// the host can vouch for.
pub fn call(
    server: &Server,
    cwd: &std::path::Path,
    (tool, field, body): (&str, &str, &str),
    limits: Limits,
) -> Result<String, String> {
    let until = Instant::now() + limits.wait;
    let (mut child, group, watcher) = start(server, cwd)?;
    let stdout = child.stdout.take().ok_or("no output to read")?;
    let heard = reader(stdout, limits.cap);
    let outcome = converse(&mut child, &heard, (tool, field, body), until);
    drop(child.stdin.take());
    writfold_runtime::process::end_group(group, writfold_runtime::process::GRACE);
    drop(watcher);
    #[expect(
        clippy::let_underscore_must_use,
        reason = "the child may already have exited"
    )]
    let _ = child.wait();
    outcome.map_err(|why| format!("MCP server {}: {why}", server.name))
}

#[cfg(test)]
mod tests;
