//! A real session over the provider adapter (#454), against a server on
//! this machine that plays recorded streams: the binary reads the key from
//! the environment, sends a request the engine released, runs the tool the
//! stream called, sends the result back and settles on the text. The key
//! reaches the server as a header and appears nowhere else: not in the
//! output, the journal, or the session ledger.
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use writfold_runtime::testdir::Dir;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const KEY: &str = "sk-test-LIVE-SENTINEL-0123456789";
const CALL: &str = include_str!("../src/provider/fixtures/call.sse");
const TEXT: &str = include_str!("../src/provider/fixtures/text.sse");

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

fn git(dir: &Path, args: &[&str]) -> TestResult {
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

fn world(name: &str) -> TestResult<(Dir, PathBuf, String)> {
    let dir = Dir::new(&format!("provider-{name}"))?;
    std::fs::create_dir_all(dir.join("tmp"))?;
    let kb = dir.join("kb");
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    put(
        &kb.join("src/config.rs"),
        "pub const DEFAULT_MS: u64 = 5;\npub const MAX_MS: u64 = 50;\n",
    )?;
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
        "review",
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

/// Whether headers and the announced body have all arrived.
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

/// A server that plays one stream per connection and keeps the requests.
fn serve(streams: Vec<&'static str>) -> TestResult<(String, Arc<Mutex<Vec<String>>>)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let base = format!("http://{}", listener.local_addr()?);
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in streams {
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
            if let Ok(mut log) = log.lock() {
                log.push(String::from_utf8_lossy(&raw).into_owned());
            }
            let head =
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
            let _ = socket.write_all(head.as_bytes());
            let _ = socket.write_all(stream.as_bytes());
        }
    });
    Ok((base, seen))
}

fn agent(kb: &Path, run: &str, base: &str, key: Option<&str>) -> TestResult<(String, i32)> {
    let mut command = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"));
    command
        .env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(kb)
        .arg("--kb")
        .arg(kb)
        .args(["--run", run, "--session", "s-live", "--model", "openai"])
        .args(["--prompt", "Check the config default."])
        .env_remove("OPENAI_API_KEY")
        // Never the operator's own stored sign-in.
        .env("XDG_CONFIG_HOME", "/nonexistent/writfold-test-config")
        .env("OPENAI_BASE_URL", base)
        .env("XDG_STATE_HOME", kb.with_file_name("state"));
    if let Some(key) = key {
        command.env("OPENAI_API_KEY", key);
    }
    let out = command.output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    Ok((text, out.status.code().unwrap_or(-1)))
}

/// Every file under `dir`, read as lossy text.
fn everything(dir: &Path, into: &mut String) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            everything(&path, into);
        } else if let Ok(bytes) = std::fs::read(&path) {
            into.push_str(&String::from_utf8_lossy(&bytes));
        }
    }
}

#[test]
fn a_session_runs_the_streamed_call_and_settles_and_the_key_stays_in_its_header() -> TestResult {
    let (_dir, kb, run) = world("e2e")?;
    let (base, seen) = serve(vec![CALL, TEXT])?;
    let (text, code) = agent(&kb, &run, &base, Some(KEY))?;
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("Read(src/config.rs)"), "{text}");
    assert!(text.contains("Café is open."), "{text}");
    let sent = seen.lock().map(|l| l.clone()).unwrap_or_default();
    assert_eq!(sent.len(), 2, "one request per model step: {sent:?}");
    assert!(
        sent[0]
            .to_lowercase()
            .contains(&format!("authorization: bearer {KEY}").to_lowercase())
    );
    let second = sent[1].split("\r\n\r\n").nth(1).unwrap_or("");
    assert!(second.contains("function_call_output"), "{second}");
    assert!(
        second.contains("DEFAULT_MS"),
        "the tool's result went back: {second}"
    );
    let mut kept = String::new();
    everything(&kb, &mut kept);
    assert!(!kept.contains(KEY), "the key is in the project's files");
    assert!(!text.contains(KEY), "the key is in the output");
    Ok(())
}

#[test]
fn no_key_in_the_environment_starts_nothing_and_says_where_it_is_read() -> TestResult {
    let (_dir, kb, run) = world("nokey")?;
    let (text, code) = agent(&kb, &run, "http://127.0.0.1:9", None)?;
    assert_ne!(code, 0);
    assert!(text.contains("OPENAI_API_KEY is not set"), "{text}");
    Ok(())
}

#[test]
fn a_key_is_never_sent_to_an_insecure_remote_address() -> TestResult {
    let (_dir, kb, run) = world("plain")?;
    let (text, code) = agent(&kb, &run, "http://example.invalid", Some(KEY))?;
    assert_ne!(code, 0);
    assert!(text.contains("must be https"), "{text}");
    assert!(!text.contains(KEY), "{text}");
    Ok(())
}
