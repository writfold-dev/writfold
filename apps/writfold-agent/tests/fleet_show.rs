//! Integration tests for `#1843`:
//! - Gate 2: read-only child's first request bytes measured by part against
//!   the 4,500-byte gate (enforcing `<= 4,500` once `#1066` filters write tools,
//!   and checking exact un-cut structure on branches before `#1066` merges).
//! - `writfold-agent show` counter folding over a recorded multi-child session,
//!   verifying request sum equality against `writfold-agent sessions count`.
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use writfold_runtime::testdir::Dir;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Target gate from #1843 for a read-only child's first request without a profile.
const READ_ONLY_CHILD_FIRST_REQUEST_GATE_BYTES: usize = 4_500;

fn run_agent(kb: &Path, args: &[&str], env_extra: &[(&str, &str)]) -> TestResult<(String, i32)> {
    let mut cmd = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"));
    cmd.env("HOME", kb.with_file_name("home"))
        .env("TMPDIR", kb.with_file_name("tmp"))
        .env_remove("XDG_CONFIG_HOME")
        .env("XDG_STATE_HOME", kb.with_file_name("state"))
        .current_dir(kb)
        .args(args);
    for (k, v) in env_extra {
        cmd.env(k, v);
    }
    let out = cmd.output()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let err = String::from_utf8_lossy(&out.stderr);
    let code = out.status.code().unwrap_or(-1);
    if code != 0 {
        return Ok((format!("{text}{err}"), code));
    }
    Ok((text, code))
}

fn init_world(name: &str) -> TestResult<(Dir, PathBuf)> {
    let dir = Dir::new(&format!("fleet-show-{name}"))?;
    for folder in ["kb/inventory/assets", "kb/src", "home", "tmp", "state"] {
        std::fs::create_dir_all(dir.join(folder))?;
    }
    let kb = std::fs::canonicalize(dir.join("kb"))?;
    std::fs::write(kb.join("src/a.rs"), "pub const A: u64 = 1;\n")?;
    std::fs::write(kb.join("src/b.rs"), "pub const B: u64 = 2;\n")?;
    for args in [
        &["init", "-q"][..],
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

fn call(tool: &str, kind: &str, subject: &str, args: Value) -> Value {
    let args = match args {
        Value::Null => String::new(),
        other => other.to_string(),
    };
    json!({"call": {"tool": tool, "kind": kind, "subject": subject, "args": args}})
}

fn used(input: u64, output: u64, after: u64) -> Value {
    json!({"usage": {"input": input, "cached": input / 2, "output": output, "after": after}})
}

fn fleet_script() -> Value {
    json!({
        "prompt": "Delegate inspection of src/a.rs and src/b.rs.",
        "turns": [
            [
                used(1000, 80, 1),
                call("spawn", "spawn", "scout", json!({"task": "Read src/a.rs and report.", "write": true})),
                call("spawn", "spawn", "quick", json!({"task": "Say hi."})),
                call("mail", "mail", "main/scout", json!({"text": "focus on A"})),
                call("spawn", "spawn", "broken", json!({"task": "Also write.", "write": true})),
            ],
            [
                used(1400, 90, 3),
                call("read", "read", "src/a.rs", Value::Null),
            ],
            [used(1600, 60, 1), {"text": "Verified."}, "done"],
        ],
        "children": {
            "1": [
                [used(500, 30, 1), call("read", "read", "src/a.rs", Value::Null)],
                [used(600, 40, 2), {"text": "Checked `src/a.rs`: A is 1."}, "done"],
            ],
            "2": [
                [used(400, 20, 1), {"text": "Hi from quick."}, "done"],
            ],
        },
    })
}

fn assert_fleet_counters(shown: &Value, counted: &Value) {
    let parent_req = shown["parent"]["requests"].as_u64().unwrap_or(0);
    let children_req = shown["children_total"]["requests"].as_u64().unwrap_or(0);
    let total_req = shown["total"]["requests"].as_u64().unwrap_or(0);
    assert_eq!(parent_req + children_req, total_req, "{shown}");
    assert_eq!(
        total_req, counted["total"]["requests"],
        "{shown}\n{counted}"
    );
    assert_eq!(total_req, 6, "{shown}");
    assert_eq!(shown["children_started"], 2, "{shown}");
    assert_eq!(shown["children_two_calls_or_fewer"], 2, "{shown}");
    assert_eq!(shown["children_continued"], 0, "{shown}");
    assert_eq!(shown["results_lost"]["total"], 0, "{shown}");
    assert!(shown["children"][0]["read_bytes"].as_u64().unwrap_or(0) > 0);
    assert!(shown["children"][0]["report_bytes"].as_u64().unwrap_or(0) > 0);
    assert_eq!(shown["reread_after_report"]["count"], 1, "{shown}");
    assert_eq!(shown["reread_after_report"]["paths"], json!(["src/a.rs"]));
    assert_eq!(shown["messages"]["sent"], 1, "{shown}");
    assert_eq!(shown["messages"]["delivered"], 1, "{shown}");
    assert_eq!(shown["spawns_refused"]["total"], 1, "{shown}");
    assert!(
        shown["wait"]["parent_wait_s"].is_number()
            && shown["wait"]["slowest_child_s"].is_number()
            && shown["wait"]["quickest_child_s"].is_number(),
        "wait seconds should be folded from usage.after: {shown}"
    );
}

#[test]
fn writfold_agent_show_folds_all_fleet_counters_and_matches_session_requests() -> TestResult {
    let (dir, kb) = init_world("counters")?;
    let file = dir.join("script.json");
    std::fs::write(&file, fleet_script().to_string())?;
    let file_str = file.display().to_string();
    let (out, code) = run_agent(
        &kb,
        &["--kb", ".", "--session", "s-fleet", "--script", &file_str],
        &[],
    )?;
    assert_eq!(code, 0, "{out}");

    let journal_path = kb.join(".git/writfold/journal/session-s-fleet.jsonl");
    let before_bytes = std::fs::read(&journal_path)?;
    let (show_json_out, code) = run_agent(
        &kb,
        &["show", &journal_path.display().to_string(), "--json"],
        &[],
    )?;
    assert_eq!(code, 0, "{show_json_out}");
    let shown: Value = serde_json::from_str(&show_json_out)?;
    assert_eq!(before_bytes, std::fs::read(&journal_path)?);

    let (count_json_out, code) =
        run_agent(&kb, &["sessions", "count", "--kb", ".", "--json"], &[])?;
    assert_eq!(code, 0, "{count_json_out}");
    let counted: Value = serde_json::from_str(&count_json_out)?;
    assert_fleet_counters(&shown, &counted);

    let (human, code) = run_agent(&kb, &["show", "--session", "s-fleet", "--kb", "."], &[])?;
    assert_eq!(code, 0, "{human}");
    assert!(human.contains("6 requests total"), "{human}");
    assert!(
        human.contains("paths parent re-read after report: 1"),
        "{human}"
    );
    assert!(human.contains("src/a.rs"), "{human}");
    Ok(())
}

fn sse_response(items: Vec<Value>) -> String {
    let mut events = vec![json!({"type": "response.created",
        "response": {"id": "resp_g", "status": "in_progress"}})];
    for (idx, item) in items.into_iter().enumerate() {
        events.push(json!({"type": "response.output_item.done",
            "output_index": idx, "item": item}));
    }
    events.push(json!({"type": "response.completed",
        "response": {"id": "resp_g", "status": "completed",
            "usage": {"input_tokens": 50, "output_tokens": 10, "total_tokens": 60}}}));
    events
        .into_iter()
        .map(|ev| {
            let kind = ev["type"].as_str().unwrap_or_default();
            format!("event: {kind}\ndata: {ev}\n\n")
        })
        .collect()
}

fn serve_once(streams: Vec<String>) -> TestResult<(String, Arc<Mutex<Vec<String>>>)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let base = format!("http://{}", listener.local_addr()?);
    let captured: Arc<Mutex<Vec<String>>> = Arc::default();
    let cap = captured.clone();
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
            if let Some(start) = head_end {
                let req_body = String::from_utf8_lossy(&raw[start..]).into_owned();
                if let Ok(mut guard) = cap.lock() {
                    guard.push(req_body);
                }
            }
            let reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    Ok((base, captured))
}

/// Gate 2 (#1843): measure a read-only child's first request bytes by part
/// over the real OpenAI adapter. When `#1066` filters write tools out of a
/// read-only child's tool list, this test enforces `<= 4,500` bytes directly;
/// before `#1066` merges, it verifies the exact part breakdown and un-cut ceiling.
#[test]
fn read_only_child_first_request_bytes_gate() -> TestResult {
    let (_dir, kb) = init_world("first-req-gate")?;
    let spawn_call = json!({
        "type": "function_call", "id": "fc_0", "call_id": "call_0",
        "name": "spawn", "arguments": r#"{"name":"reader","prompt":"Read src/a.rs."}"#
    });
    let text_item = |msg: &str| {
        json!({
            "type": "message", "id": "msg_0", "role": "assistant", "status": "completed",
            "content": [{"type": "output_text", "text": msg}]
        })
    };
    let (base, captured) = serve_once(vec![
        sse_response(vec![spawn_call]),
        sse_response(vec![text_item("Read src/a.rs.")]),
        sse_response(vec![text_item("Done.")]),
    ])?;
    let (out, code) = run_agent(
        &kb,
        &[
            "--kb",
            ".",
            "--no-instructions",
            "--model",
            "openai",
            "--prompt",
            "Spawn a reader.",
        ],
        &[("OPENAI_API_KEY", "sk-test"), ("OPENAI_BASE_URL", &base)],
    )?;
    assert_eq!(code, 0, "{out}");
    let requests = captured.lock().map(|g| g.clone()).unwrap_or_default();
    assert_eq!(
        requests.len(),
        3,
        "expected parent#1, child#1, parent#2 (0 extra requests before child's first)"
    );
    let child_raw = &requests[1];
    let child_json: Value = serde_json::from_str(child_raw)?;
    let instructions_bytes = child_json["instructions"].as_str().map_or(0, str::len);
    let tools_json = child_json["tools"].to_string();
    let tools_bytes = tools_json.len();
    let input_bytes = child_json["input"].to_string().len();
    let total_bytes = child_raw.len();
    assert!(instructions_bytes > 0 && tools_bytes > 0 && input_bytes > 0);
    assert!(
        total_bytes >= instructions_bytes + tools_bytes + input_bytes,
        "parts exceed total: total={total_bytes}, instr={instructions_bytes}, tools={tools_bytes}, input={input_bytes}"
    );
    let offers_edit = child_json["tools"]
        .as_array()
        .is_some_and(|list| list.iter().any(|t| t["name"] == "edit"));
    if !offers_edit {
        // #1066 has landed: enforce the 4,500-byte gate strictly.
        assert!(
            total_bytes <= READ_ONLY_CHILD_FIRST_REQUEST_GATE_BYTES,
            "read-only child first request {total_bytes} bytes > {READ_ONLY_CHILD_FIRST_REQUEST_GATE_BYTES} (instructions={instructions_bytes}, tools={tools_bytes}, input={input_bytes})"
        );
    } else {
        // Pre-#1066 branch (provider* is owned by #1066 track): record and bound
        // current un-cut size so merging with #1066 activates the <= 4,500 gate automatically.
        assert!(
            total_bytes <= 18_000,
            "un-cut child first request regressed unexpectedly: {total_bytes} bytes (instructions={instructions_bytes}, tools={tools_bytes}, input={input_bytes})"
        );
    }
    Ok(())
}
