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

/// A child of the agent that asks, as `spawn` names one without `tree`: in
/// the shared tree and without write.
fn spawns(name: &str) -> &'static str {
    asks(&[(
        "spawn",
        serde_json::json!({"name": name, "prompt": "Do it."}),
    )])
}

fn writes(file: &str) -> &'static str {
    asks(&[(
        "run",
        serde_json::json!({"command": format!("echo x > {file}"), "write": true,
            "why": "to write it"}),
    )])
}

/// Run one prompt over `streams` and give back every request sent.
fn over(kb: &Path, run: &str, streams: Vec<&'static str>) -> TestResult<(String, String)> {
    let (base, seen) = serve(streams)?;
    let (text, _) = agent(kb, run, &base, Some(KEY))?;
    let sent = seen.lock().map(|l| l.join("\n")).unwrap_or_default();
    Ok((text, sent))
}

/// What the run tool says to an agent that asks to write and may not.
const NO_WRITE: &str = "holds no write grant";

#[test]
fn a_child_without_write_does_not_write_with_run() -> TestResult {
    let (_dir, kb, run) = world("child-write")?;
    let file = "src/by-child.txt";
    let (text, sent) = over(&kb, &run, vec![spawns("reader"), writes(file), TEXT, TEXT])?;
    assert!(!kb.join(file).exists(), "{text}");
    assert!(sent.contains(NO_WRITE), "{text}\n{sent}");
    // The same command does write for the agent that holds write. Without a
    // sandbox, as in the unit gate's container, `run` refuses every command.
    if !writfold_runtime::contain::available() {
        eprintln!("no containment here: the write by the agent that holds write is skipped");
        return Ok(());
    }
    let (text, _) = over(&kb, &run, vec![writes(file), TEXT])?;
    assert!(kb.join(file).exists(), "{text}");
    Ok(())
}

#[test]
fn a_grandchild_without_write_does_not_write_with_run() -> TestResult {
    let (_dir, kb, run) = world("grandchild-write")?;
    let file = "src/by-grandchild.txt";
    let streams = vec![
        spawns("reader"),
        spawns("deeper"),
        writes(file),
        TEXT,
        TEXT,
        TEXT,
    ];
    let (text, sent) = over(&kb, &run, streams)?;
    assert!(!kb.join(file).exists(), "{text}");
    assert!(sent.contains(NO_WRITE), "{text}\n{sent}");
    Ok(())
}

/// A standing holds the network for the session; a child whose profile does
/// not ask for it still has none.
#[test]
fn a_child_without_the_network_grant_does_not_reach_it_with_run() -> TestResult {
    let (dir, kb, run) = world("child-network")?;
    put(
        &kb.join(".writfold/agents/scout.toml"),
        "schema = \"writfold-agent-profile/2\"\nid = \"scout\"\ndescription = \"Looks.\"\nskills = []\ntools = [\"read\", \"run\"]\ninstructions = \"You look.\"\n",
    )?;
    for tool in ["read", "run"] {
        put(
            &kb.join(format!(".writfold/tools/{tool}.toml")),
            &format!("schema = \"writfold-tool/1\"\nid = \"{tool}\"\ndescription = \"A tool.\"\n"),
        )?;
    }
    put(
        &kb.join(".writfold/plans/look.toml"),
        "schema = \"writfold-plan/1\"\nname = \"look\"\nsteps = [\n  \"review: deliver:pr-comment\",\n]\n",
    )?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "a profile"])?;
    let used: Vec<String> = ["plan", "use", "look", "--run", &run]
        .map(str::to_owned)
        .into();
    let out = writfold_app::kb::main(&used, kb.clone());
    assert!(out.stderr.is_empty(), "{}{}", out.stdout, out.stderr);
    put(
        &dir.join("home/.config/writfold/harness.toml"),
        "schema = \"writfold-harness/1\"\n[effects]\nnetwork = \"held\"\n",
    )?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let reach = asks(&[(
        "run",
        serde_json::json!({"command":
            format!("python3 -c 'import socket; socket.create_connection((\"127.0.0.1\", {port}), 5)'"),
            "network": true, "why": "to reach it"}),
    )]);
    let spawn = asks(&[(
        "spawn",
        serde_json::json!({"profile": "scout", "prompt": "Look."}),
    )]);
    let (base, seen) = serve(vec![spawn, reach, TEXT, TEXT])?;
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(&kb)
        .arg("--kb")
        .arg(&kb)
        .args(["--run", &run, "--prompt", "Look."])
        .env("HOME", dir.join("home"))
        .env_remove("XDG_CONFIG_HOME")
        .env("XDG_STATE_HOME", kb.with_file_name("state"))
        .env("OPENAI_API_KEY", KEY)
        .env("OPENAI_BASE_URL", &base)
        .output()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let sent = seen.lock().map(|l| l.join("\n")).unwrap_or_default();
    assert!(
        listener.accept().is_err(),
        "the child reached out: {text}\n{sent}"
    );
    assert!(sent.contains("holds no network grant"), "{text}\n{sent}");
    Ok(())
}

/// A prompt printed without a terminal goes through the same writer as a
/// painted row (#1461): a tab is spaces, an ESC is named, and no tab cell
/// and no escape is in what is written. The request holds both as they were.
#[test]
fn a_printed_prompt_holds_no_tab_cell_and_no_escape() -> TestResult {
    let (_dir, kb, run) = world("printed")?;
    let (base, seen) = serve(vec![TEXT])?;
    let prompt = "why\tdoes \u{1b}[31mthis fail";
    let (text, code) = asked(&kb, &run, &base, Some(KEY), prompt)?;
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("why    does \\x1b[31mthis fail"), "{text:?}");
    let acted = |c: char| c == '\u{1b}' || ('\u{fdd0}'..='\u{fdd3}').contains(&c);
    assert!(!text.contains(acted), "{text:?}");
    let sent = seen.lock().map(|l| l.join("\n")).unwrap_or_default();
    assert!(sent.contains("why\\tdoes \\u001b[31mthis fail"), "{sent}");
    Ok(())
}
