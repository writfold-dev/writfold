//! The `commit` tool through a whole session with the fake provider (#853):
//! the box's standing, the site a guard rule for `git commit` judges, and
//! the harness files.
use std::{
    io::{Read, Write},
    net::TcpListener,
    path::Path,
};
use writfold_runtime::testdir::{Dir, command};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn put(path: &Path, text: &str) -> TestResult {
    std::fs::create_dir_all(path.parent().ok_or("no parent")?)?;
    std::fs::write(path, text)?;
    Ok(())
}

fn git(dir: &Path, args: &[&str]) -> TestResult<String> {
    let done = command("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.email=t@example.invalid", "-c", "user.name=t"])
        .args(args)
        .output()?;
    if !done.status.success() {
        return Err(format!("git {args:?} failed").into());
    }
    Ok(String::from_utf8_lossy(&done.stdout).trim_end().to_owned())
}

/// A repository with a change and a hook, and an operator's home beside it.
struct World {
    dir: Dir,
}

impl World {
    fn new(name: &str) -> TestResult<World> {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = Dir::new(&format!("commit-{name}"))?;
        std::fs::create_dir_all(dir.join("tmp"))?;
        put(&dir.join("kb/a"), "one\n")?;
        let world = World { dir };
        let kb = world.dir.join("kb");
        git(&kb, &["init", "-q", "-b", "main"])?;
        std::fs::create_dir_all(kb.join("inventory/assets"))?;
        git(&kb, &["add", "a"])?;
        git(&kb, &["commit", "-q", "-m", "fixture"])?;
        put(&kb.join("a"), "two\n")?;
        let hook = kb.join(".git/hooks/pre-commit");
        let marker = world.dir.join("marker");
        put(
            &hook,
            &format!("#!/bin/sh\necho ran > '{}'\n", marker.display()),
        )?;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755))?;
        world.home(
            ".gitconfig",
            "[user]\nname = Op\nemail = op@example.invalid\n",
        )?;
        Ok(world)
    }

    fn home(&self, name: &str, text: &str) -> TestResult {
        put(&self.dir.join("home").join(name), text)
    }

    /// One session in which the model calls `commit` once, then says Done.
    fn session(&self) -> TestResult<String> {
        let kb = self.dir.join("kb");
        let arguments = serde_json::json!({"message": "Say two", "paths": ["a"]});
        let (base, seen) = serve(vec![calls(&arguments.to_string()), done()])?;
        let out = command(env!("CARGO_BIN_EXE_writfold-agent"))
            .env("TMPDIR", self.dir.join("tmp"))
            .env("HOME", self.dir.join("home"))
            .env("XDG_CONFIG_HOME", "/nonexistent/writfold-test-config")
            .env("XDG_STATE_HOME", self.dir.join("state"))
            .env("OPENAI_BASE_URL", base)
            .env("OPENAI_API_KEY", "test-key")
            .current_dir(&kb)
            .arg("--kb")
            .arg(&kb)
            .args(["--session", "s-commit", "--model", "openai"])
            .args(["--prompt", "Commit it."])
            .output()?;
        let sent = seen.lock().map(|all| all.join("\n")).unwrap_or_default();
        Ok(String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr)
            + &sent)
    }

    fn subject(&self) -> TestResult<String> {
        git(&self.dir.join("kb"), &["log", "-1", "--format=%s %an"])
    }
}

type Seen = std::sync::Arc<std::sync::Mutex<Vec<String>>>;

fn serve(streams: Vec<String>) -> TestResult<(String, Seen)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let base = format!("http://{}", listener.local_addr()?);
    let seen = Seen::default();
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
            let answer = format!("{head}{stream}");
            if socket.write_all(answer.as_bytes()).is_err() {
                return;
            }
        }
    });
    Ok((base, seen))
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

fn stream(events: &[serde_json::Value]) -> String {
    (events.iter())
        .map(|data| {
            let kind = data["type"].as_str().unwrap_or_default();
            format!("event: {kind}\ndata: {data}\n\n")
        })
        .collect()
}

fn completed() -> serde_json::Value {
    serde_json::json!({"type": "response.completed", "response": {"id": "r",
        "status": "completed",
        "usage": {"input_tokens": 2, "output_tokens": 1, "total_tokens": 3}}})
}

fn calls(arguments: &str) -> String {
    let item = serde_json::json!({"type": "function_call", "id": "fc", "call_id": "c",
        "name": "commit", "arguments": arguments});
    stream(&[
        serde_json::json!({"type": "response.created",
            "response": {"id": "r", "status": "in_progress"}}),
        serde_json::json!({"type": "response.output_item.added", "output_index": 0,
            "item": {"type": "function_call", "id": "fc", "call_id": "c",
                     "name": "commit", "arguments": ""}}),
        serde_json::json!({"type": "response.function_call_arguments.done",
            "item_id": "fc", "output_index": 0, "arguments": arguments}),
        serde_json::json!({"type": "response.output_item.done", "output_index": 0,
            "item": item}),
        completed(),
    ])
}

fn done() -> String {
    stream(&[
        serde_json::json!({"type": "response.created",
            "response": {"id": "r", "status": "in_progress"}}),
        serde_json::json!({"type": "response.output_text.delta", "item_id": "m",
            "output_index": 0, "content_index": 0, "delta": "Done."}),
        completed(),
    ])
}

const HELD: &str = "schema = \"writfold-harness/1\"\n[effects]\ncommit = \"held\"\n";
const OPERATORS: &str = ".config/writfold/harness.toml";

#[test]
fn a_commit_the_operator_holds_is_made_as_them_with_no_hook() -> TestResult {
    let world = World::new("held")?;
    world.home(OPERATORS, HELD)?;
    let text = world.session()?;
    assert_eq!(world.subject()?, "Say two Op", "{text}");
    assert!(!world.dir.join("marker").exists(), "{text}");
    assert!(text.contains("⎿ hooks not run: pre-commit"), "{text}");
    assert!(text.contains("1 file · +1 -1 · a"), "{text}");
    Ok(())
}

#[test]
fn a_commit_asks_and_with_no_operator_nothing_is_committed() -> TestResult {
    let world = World::new("asks")?;
    let text = world.session()?;
    assert_eq!(world.subject()?, "fixture t", "{text}");
    assert!(text.contains("there is no operator"), "{text}");
    Ok(())
}

#[test]
fn a_guard_rule_for_git_commit_judges_the_tool() -> TestResult {
    let world = World::new("rule")?;
    world.home(OPERATORS, HELD)?;
    put(
        &world.dir.join("kb/.writfold/guards/commit.toml"),
        "schema = \"writfold-guard-rule/1\"\nid = \"commit\"\nevent = \"pre-tool-use\"\ncommands = [\"git commit\"]\nrequire = [\"never\"]\naction = \"deny\"\n",
    )?;
    let text = world.session()?;
    assert_eq!(world.subject()?, "fixture t", "{text}");
    assert!(text.contains("refused at publish by rule commit"), "{text}");
    Ok(())
}

#[test]
fn a_project_file_cannot_hold_commits() -> TestResult {
    let world = World::new("project")?;
    put(&world.dir.join("kb/.writfold/harness.toml"), HELD)?;
    let text = world.session()?;
    assert!(
        text.contains("line 3") && text.contains("`commit = \"held\"` is refused"),
        "{text}"
    );
    assert_eq!(world.subject()?, "fixture t", "{text}");
    Ok(())
}
