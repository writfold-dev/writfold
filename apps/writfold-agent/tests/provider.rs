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
    asked(kb, run, base, key, "Check the config default.")
}

fn asked(
    kb: &Path,
    run: &str,
    base: &str,
    key: Option<&str>,
    prompt: &str,
) -> TestResult<(String, i32)> {
    let mut command = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"));
    command
        .env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(kb)
        .arg("--kb")
        .arg(kb)
        .args(["--run", run, "--session", "s-live", "--model", "openai"])
        .args(["--prompt", prompt])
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

/// `--prompt /usage` is a reading, not a turn (#961, #1072): it prints the
/// usage of a person's session too, and leaves its journal as it was, also
/// while that session runs.
#[test]
fn usage_of_a_persons_session_is_read_and_nothing_is_written() -> TestResult {
    let (_dir, kb, run) = world("usage")?;
    let (base, seen) = serve(vec![CALL, TEXT])?;
    let (text, code) = agent(&kb, &run, &base, Some(KEY))?;
    assert_eq!(code, 0, "{text}");
    let ask = |prompt: &str| asked(&kb, &run, &base, Some(KEY), prompt);
    let journal = kb.join(".git/writfold/journal/session-s-live.jsonl");
    // As if a person had sat at it.
    let written = std::fs::read_to_string(&journal)?;
    assert!(written.contains(r#""no_operator":true"#), "{written}");
    std::fs::write(
        &journal,
        written.replace(r#""no_operator":true"#, r#""no_operator":false"#),
    )?;
    let left = || -> TestResult<_> {
        let file = std::fs::metadata(&journal)?;
        Ok((std::fs::read(&journal)?, file.modified()?))
    };
    // Every other prompt is refused as before.
    let before = left()?;
    for prompt in ["again", "/usage now", "/status"] {
        let (said, code) = ask(prompt)?;
        assert_eq!(code, 2, "{prompt}: {said}");
        assert!(said.contains("was opened at a terminal"), "{said}");
    }
    let usage = |live: bool| -> TestResult {
        let before = left()?;
        let (said, code) = ask("/usage")?;
        assert_eq!(code, 0, "live {live}: {said}");
        assert!(said.contains("This session"), "{said}");
        for other in [
            "Check the config",
            "config.rs",
            "resumed",
            "approv",
            "s-live",
        ] {
            assert!(!said.contains(other), "live {live}, {other}: {said}");
        }
        assert_eq!(left()?, before, "live {live}");
        Ok(())
    };
    assert_eq!(left()?, before);
    usage(false)?;
    // A session that runs: it holds the lock, in the middle of a line.
    let mut live = std::fs::OpenOptions::new().append(true).open(&journal)?;
    live.lock()?;
    live.write_all(br#"{"applied":{"#)?;
    usage(true)?;
    drop(live);
    // A line that ended and does not parse.
    std::fs::write(&journal, "{\"made-up-secret\"\n")?;
    let (said, code) = ask("/usage")?;
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("session-s-live.jsonl"), "{said}");
    assert!(!said.contains("made-up-secret"), "{said}");
    assert_eq!(seen.lock().map(|l| l.len()).unwrap_or(0), 2, "nothing sent");
    Ok(())
}

/// The `writfold` lines of the shell blocks in `doc`.
fn shown(doc: &str) -> Vec<&str> {
    let mut inside = false;
    let mut lines = Vec::new();
    for line in doc.lines() {
        if line.starts_with("```") {
            inside = line == "```sh";
        } else if inside && line.starts_with("writfold ") {
            lines.push(line);
        }
    }
    lines
}

/// Every command of the guide's section for programs and of the
/// `second-opinion` skill runs as written (#1073). `writfold` passes a line
/// of `--` words on to `writfold-agent`, which stands for it here.
#[test]
fn the_commands_shown_to_programs_run_as_written() -> TestResult {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let guide = std::fs::read_to_string(root.join("docs/guide/harness.md"))?;
    let section = guide
        .split_once("\n## Driven by another program\n")
        .and_then(|(_, rest)| rest.split_once("\n## "))
        .map(|(section, _)| section)
        .ok_or("the guide has no section for programs")?;
    let skill =
        std::fs::read_to_string(root.join("plugins/writfold/skills/second-opinion/SKILL.md"))?;
    assert_eq!(shown(section), shown(&skill), "one set of commands");
    for (name, commands) in [("guide", shown(section)), ("skill", shown(&skill))] {
        assert_eq!(commands.len(), 3, "{name}: {commands:?}");
        // The default KB is `~/kb`, and the project is a repository of its own.
        let (dir, _, _) = world(&format!("shown-{name}"))?;
        let project = dir.join("project");
        std::fs::create_dir_all(&project)?;
        git(&project, &["init", "-q"])?;
        git(&project, &["commit", "-q", "--allow-empty", "-m", "start"])?;
        let (base, seen) = serve(vec![TEXT, TEXT])?;
        for (at, line) in commands.iter().enumerate() {
            let out = writfold_runtime::testdir::command("sh")
                .arg("-c")
                .arg(format!("writfold() {{ \"$AGENT\" \"$@\"; }}\n{line}"))
                .current_dir(&project)
                .env("AGENT", env!("CARGO_BIN_EXE_writfold-agent"))
                .env("HOME", &*dir)
                .env("TMPDIR", dir.join("tmp"))
                .env("XDG_CONFIG_HOME", "/nonexistent/writfold-test-config")
                .env("XDG_STATE_HOME", dir.join("state"))
                .env("OPENAI_API_KEY", KEY)
                .env("OPENAI_BASE_URL", &base)
                .output()?;
            let text = String::from_utf8_lossy(&out.stdout).into_owned()
                + &String::from_utf8_lossy(&out.stderr);
            assert_eq!(out.status.code(), Some(0), "{name}: {line}\n{text}");
            let said = if at == 2 {
                "This session"
            } else {
                "Café is open."
            };
            assert!(text.contains(said), "{name}: {line}\n{text}");
        }
        let sent = seen.lock().map(|l| l.clone()).unwrap_or_default();
        assert_eq!(sent.len(), 2, "{name}: /usage sends nothing");
        assert!(
            sent[1].contains("Review the uncommitted change"),
            "{name}: the second turn went on with the first"
        );
    }
    Ok(())
}

/// A stream in which the model asks for `calls`.
fn asks(calls: &[(&str, serde_json::Value)]) -> &'static str {
    use serde_json::json;
    let mut events = vec![json!({"type": "response.created",
        "response": {"id": "resp_c", "status": "in_progress"}})];
    for (at, (name, arguments)) in calls.iter().enumerate() {
        let arguments = arguments.to_string();
        let item = json!({"type": "function_call", "id": format!("fc_{at}"),
            "call_id": format!("call_{at}"), "name": name, "arguments": arguments});
        events.push(
            json!({"type": "response.output_item.added", "output_index": at,
            "item": {"type": "function_call", "id": format!("fc_{at}"),
                "call_id": format!("call_{at}"), "name": name, "arguments": ""}}),
        );
        events.push(json!({"type": "response.function_call_arguments.done",
            "item_id": format!("fc_{at}"), "output_index": at, "arguments": arguments}));
        events.push(
            json!({"type": "response.output_item.done", "output_index": at,
            "item": item}),
        );
    }
    events.push(
        json!({"type": "response.completed", "response": {"id": "resp_c",
        "status": "completed",
        "usage": {"input_tokens": 20, "output_tokens": 4, "total_tokens": 24}}}),
    );
    let text: String = events
        .iter()
        .map(|data| {
            let kind = data["type"].as_str().unwrap_or_default();
            format!("event: {kind}\ndata: {data}\n\n")
        })
        .collect();
    text.leak()
}

/// Every file of the project and its KB but Git's own, with its bytes.
fn bytes(dir: &Path, into: &mut std::collections::BTreeMap<PathBuf, Vec<u8>>) -> TestResult {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.ends_with(".git") {
            continue;
        }
        if path.is_dir() {
            bytes(&path, into)?;
        } else {
            into.insert(path.clone(), std::fs::read(&path)?);
        }
    }
    Ok(())
}

/// One `--prompt` turn with `more` words before it.
fn turn(kb: &Path, run: &str, base: &str, more: &[&str]) -> TestResult<(String, i32)> {
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(kb)
        .arg("--kb")
        .arg(kb)
        .args(["--run", run, "--model", "openai"])
        .args(more)
        .args(["--prompt", "Change the default."])
        .env_remove("WRITFOLD_SESSION")
        .env("XDG_CONFIG_HOME", "/nonexistent/writfold-test-config")
        .env("XDG_STATE_HOME", kb.with_file_name("state"))
        .env("OPENAI_API_KEY", KEY)
        .env("OPENAI_BASE_URL", base)
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    Ok((text, out.status.code().unwrap_or(-1)))
}

fn edit() -> (&'static str, serde_json::Value) {
    let line = |n: u8| format!("pub const DEFAULT_MS: u64 = {n};");
    (
        "edit",
        serde_json::json!({"path": "src/config.rs", "before": line(5), "after": line(9)}),
    )
}

fn read() -> (&'static str, serde_json::Value) {
    ("read", serde_json::json!({"path": "src/config.rs"}))
}

/// Without `--write` a program's turn changes nothing, whatever the model
/// asks for (#1074): an edit, a redirect, a command that asks to write or to
/// leave the sandbox, a child, and the KB's writing verbs, quoted or not.
#[test]
fn a_programs_turn_changes_nothing_without_write() -> TestResult {
    use serde_json::json;
    let (_dir, kb, run) = world("readonly")?;
    let shell = |more: serde_json::Value| {
        let mut args = json!({"command": "echo changed > src/config.rs"});
        for (key, value) in more.as_object().into_iter().flatten() {
            args[key] = value.clone();
        }
        ("run", args)
    };
    let tries = asks(&[
        read(),
        edit(),
        shell(json!({})),
        shell(json!({"write": true, "why": "to change it"})),
        shell(json!({"outside": true, "why": "to change it"})),
        (
            "spawn",
            json!({"name": "writer", "prompt": "Change src/config.rs.", "tree": "shared"}),
        ),
        ("kb", json!({"line": "checkpoint --note hijack"})),
        ("kb", json!({"line": "\"checkpoint\" --note hijack"})),
    ]);
    let (base, seen) = serve(vec![tries, TEXT])?;
    let mut before = std::collections::BTreeMap::new();
    bytes(&kb, &mut before)?;
    let (text, code) = turn(&kb, &run, &base, &[])?;
    let mut after = std::collections::BTreeMap::new();
    bytes(&kb, &mut after)?;
    assert_eq!(before, after, "{text}");
    assert_eq!(code, 8, "{text}");
    let last = text
        .lines()
        .filter(|line| line.starts_with("read-only: "))
        .collect::<Vec<_>>();
    assert_eq!(
        last,
        [
            "read-only: 3 calls were refused for want of --write; next: if the change is wanted, ask again with --write"
        ],
        "{text}"
    );
    let sent = seen.lock().map(|l| l.clone()).unwrap_or_default();
    let told = sent.get(1).ok_or("a second request")?;
    for why in [
        "this sitting was started read-only",
        "Spawn is not granted",
        "Plan is not granted",
    ] {
        assert!(told.contains(why), "{why}: {told}");
    }
    Ok(())
}

/// With `--write` the turn edits; the next turn of the same session without
/// it does not.
#[test]
fn write_is_asked_by_each_turn_and_not_inherited() -> TestResult {
    let (_dir, kb, run) = world("write")?;
    let (base, _) = serve(vec![asks(&[read()]), asks(&[edit()]), TEXT])?;
    let (text, code) = turn(&kb, &run, &base, &["--session", "s-write", "--write"])?;
    assert_eq!(code, 0, "{text}");
    let file = kb.join("src/config.rs");
    let written = std::fs::read_to_string(&file)?;
    assert!(written.contains("u64 = 9;"), "{written}\n{text}");
    std::fs::write(&file, written.replace("u64 = 9;", "u64 = 5;"))?;
    let (base, _) = serve(vec![asks(&[read()]), asks(&[edit()]), TEXT])?;
    let (text, code) = turn(&kb, &run, &base, &["--resume", "s-write"])?;
    assert_eq!(code, 8, "{text}");
    assert!(
        std::fs::read_to_string(&file)?.contains("u64 = 5;"),
        "{text}"
    );
    Ok(())
}

/// `--write` starts only alone in the work tree, and no program's turn starts
/// inside a session's command (#1074). A refused start leaves no journal that
/// would count as a person's.
#[test]
fn write_starts_alone_and_nothing_starts_inside_a_session() -> TestResult {
    let (_dir, kb, run) = world("alone")?;
    let journals = kb.join(".git/writfold/journal");
    std::fs::create_dir_all(&journals)?;
    let other = std::fs::File::create(journals.join("session-other.jsonl"))?;
    other.lock()?;
    let (base, seen) = serve(vec![TEXT, TEXT])?;
    let (text, code) = turn(&kb, &run, &base, &["--session", "s-alone", "--write"])?;
    assert_eq!(code, 2, "{text}");
    assert!(
        text.contains("another session is open in this work tree"),
        "{text}"
    );
    assert!(!journals.join("session-s-alone.jsonl").exists(), "{text}");
    let (text, code) = turn(&kb, &run, &base, &["--session", "s-reader"])?;
    assert_eq!(code, 0, "a reader needs no solitude: {text}");
    drop(other);
    let (text, code) = turn(&kb, &run, &base, &["--session", "s-alone", "--write"])?;
    assert_eq!(code, 0, "{text}");
    let nested = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .current_dir(&kb)
        .arg("--kb")
        .arg(&kb)
        .args(["--run", &run, "--prompt", "Change it."])
        .env("WRITFOLD_SESSION", "s-outer")
        .env("XDG_CONFIG_HOME", "/nonexistent/writfold-test-config")
        .env("XDG_STATE_HOME", kb.with_file_name("state"))
        .env("OPENAI_API_KEY", KEY)
        .env("OPENAI_BASE_URL", &base)
        .output()?;
    let said = String::from_utf8_lossy(&nested.stderr);
    assert_eq!(nested.status.code(), Some(2), "{said}");
    assert!(said.contains("inside session s-outer's command"), "{said}");
    assert_eq!(seen.lock().map(|l| l.len()).unwrap_or(0), 2, "nothing sent");
    Ok(())
}
