//! Integration tests for `#1422` (first-request host environment block),
//! `#1909` (per-step call cap in instructions), and `#1912` (`search` schema).
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use writfold_runtime::testdir::Dir;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const KEY: &str = "sk-test-ENV-BLOCK-SENTINEL-9876543210";

fn sse_text(msg: &str) -> String {
    let items = [
        json!({"type": "response.output_item.done", "item": {
            "type": "message", "id": "msg_0", "role": "assistant", "status": "completed",
            "content": [{"type": "output_text", "text": msg}]
        }}),
        json!({"type": "response.completed", "response": {
            "id": "resp_0", "status": "completed",
            "usage": {"input_tokens": 40, "output_tokens": 8, "total_tokens": 48}
        }}),
    ];
    items
        .into_iter()
        .map(|ev| format!("data: {ev}\n\n"))
        .collect()
}

fn serve(streams: Vec<String>) -> TestResult<(String, Arc<Mutex<Vec<String>>>)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let base = format!("http://{}", listener.local_addr()?);
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = seen.clone();
    std::thread::spawn(move || {
        for body in streams {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut raw = Vec::new();
            let mut buf = [0_u8; 4096];
            let mut head_end = None;
            let mut content_len = 0_usize;
            while let Ok(n) = stream.read(&mut buf) {
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&buf[..n]);
                if head_end.is_none()
                    && let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n")
                {
                    head_end = Some(pos + 4);
                    let header = String::from_utf8_lossy(&raw[..pos]);
                    for line in header.lines() {
                        if let Some((k, v)) = line.split_once(':')
                            && k.eq_ignore_ascii_case("content-length")
                        {
                            content_len = v.trim().parse().unwrap_or(0);
                        }
                    }
                }
                if let Some(start) = head_end
                    && raw.len().saturating_sub(start) >= content_len
                {
                    break;
                }
            }
            if let Some(start) = head_end
                && let Ok(mut guard) = log.lock()
            {
                guard.push(String::from_utf8_lossy(&raw[start..]).into_owned());
            }
            let reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    Ok((base, seen))
}

fn init_world(name: &str) -> TestResult<(Dir, PathBuf)> {
    let dir = Dir::new(&format!("env-block-{name}"))?;
    for folder in [
        "kb/inventory/assets",
        "kb/.writfold/gates",
        "home",
        "tmp",
        "state",
    ] {
        std::fs::create_dir_all(dir.join(folder))?;
    }
    let kb = std::fs::canonicalize(dir.join("kb"))?;
    std::fs::write(
        kb.join(".writfold/gates/quick.toml"),
        "schema = \"writfold-gate/1\"\nid = \"quick\"\ncommand = [\"true\"]\n",
    )?;
    for args in [
        &["init", "-q", "-b", "topic/env"][..],
        &["add", "-A"],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-qm",
            "seed",
        ],
    ] {
        let status = writfold_runtime::testdir::command("git")
            .arg("-C")
            .arg(&kb)
            .args(args)
            .status()?;
        assert!(status.success(), "git {args:?} failed");
    }
    Ok((dir, kb))
}

fn run_turn(kb: &Path, base: &str, args: &[&str]) -> TestResult {
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("HOME", kb.with_file_name("home"))
        .env("TMPDIR", kb.with_file_name("tmp"))
        .env("XDG_CONFIG_HOME", "/nonexistent/writfold-test-config")
        .env("XDG_STATE_HOME", kb.with_file_name("state"))
        .env("OPENAI_API_KEY", KEY)
        .env("OPENAI_BASE_URL", base)
        .current_dir(kb)
        .arg("--kb")
        .arg(kb)
        .args(args)
        .output()?;
    if !out.status.success() {
        return Err(format!(
            "exit {:?}: {}{}",
            out.status.code(),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    Ok(())
}

#[test]
fn first_request_carries_deterministic_environment_block_and_preserves_prefix_on_mode_change()
-> TestResult {
    let (_dir, kb) = init_world("e2e")?;
    let (base, seen) = serve(vec![sse_text("ok 1"), sse_text("ok 2")])?;
    run_turn(
        &kb,
        &base,
        &[
            "--session",
            "s-env",
            "--no-instructions",
            "--model",
            "openai",
            "--mode",
            "auto",
            "--prompt",
            "check",
        ],
    )?;
    run_turn(
        &kb,
        &base,
        &[
            "--resume",
            "s-env",
            "--no-instructions",
            "--model",
            "openai",
            "--mode",
            "confirm",
            "--prompt",
            "again",
        ],
    )?;
    let reqs = seen.lock().map(|g| g.clone()).unwrap_or_default();
    assert_eq!(reqs.len(), 2);

    let r1: Value = serde_json::from_str(&reqs[0])?;
    let r2: Value = serde_json::from_str(&reqs[1])?;
    let dev1 = r1["input"][0]["content"]
        .as_str()
        .ok_or("missing developer row 1")?;
    let dev2 = r2["input"][0]["content"]
        .as_str()
        .ok_or("missing developer row 2")?;

    // Prefix stability across resume + mid-session mode change (#1422).
    assert_eq!(dev1, dev2, "environment block must stay byte-identical");
    assert_eq!(r1["input"][0]["role"], "developer");
    assert!(dev1.lines().count() <= 15, "over 15 lines:\n{dev1}");
    assert!(dev1.starts_with("== ENVIRONMENT ==\n"), "{dev1}");
    assert!(dev1.contains(&kb.display().to_string()), "{dev1}");
    assert!(dev1.contains("branch topic/env"), "{dev1}");
    assert!(dev1.contains("commands run under `sh`"), "{dev1}");
    assert!(dev1.contains("`$HOME` and `~` are `/tmp`"), "{dev1}");
    assert!(dev1.contains("mode: auto"), "{dev1}");
    assert!(dev1.contains("checks: quick"), "{dev1}");
    assert!(!dev1.contains(KEY), "secret leaked into environment block");
    // The mode switch to confirm is delivered as a later message, not by
    // mutating the opening environment block.
    assert!(
        r2["input"].to_string().contains("switched to confirm"),
        "{}",
        r2["input"]
    );
    Ok(())
}
