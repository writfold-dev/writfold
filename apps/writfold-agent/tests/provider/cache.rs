//! What two following requests of a session share (#912, #990): the bytes
//! up to the end of `input` begin the next request's, over calls, an edit,
//! resumes and a mode change; and what breaks that.
use super::*;
use serde_json::{Value, json};

const RESUMED: &str = "This is a resumed session";

/// A stream of one output item and the end of the response.
fn stream(item: Value) -> &'static str {
    let done = json!({"type": "response.output_item.done", "item": item});
    let end = json!({"type": "response.completed", "response": {"usage":
        {"input_tokens": 10, "output_tokens": 2, "total_tokens": 12}}});
    Box::leak(format!("data: {done}\n\ndata: {end}\n\n").into_boxed_str())
}

fn call(name: &str, arguments: Value) -> &'static str {
    stream(json!({"type": "function_call", "id": format!("fc_{name}"),
        "call_id": format!("call_{name}"), "name": name, "status": "completed",
        "arguments": arguments.to_string()}))
}

fn turn(kb: &Path, base: &str, how: [&str; 2], mode: &str) -> TestResult {
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(kb)
        .arg("--kb")
        .arg(kb)
        .args(how)
        .args(["--model", "openai", "--mode", mode, "--prompt", "go on"])
        .env("OPENAI_API_KEY", KEY)
        .env("XDG_CONFIG_HOME", "/nonexistent/writfold-test-config")
        .env("XDG_STATE_HOME", kb.with_file_name("state"))
        .env("OPENAI_BASE_URL", base)
        .env("WRITFOLD_CACHE_KEY", "1")
        .output()?;
    let text = String::from_utf8_lossy(&out.stderr).into_owned();
    out.status.success().then_some(()).ok_or(text.into())
}

/// A request's body: the bytes of its input, and the bytes of the rest.
fn parts(raw: &str) -> TestResult<(&str, &str)> {
    let body = raw.split_once("\r\n\r\n").ok_or("no body")?.1;
    let at = body.rfind("],\"instructions\":").ok_or("no instructions")?;
    Ok(body.split_at(at))
}

#[test]
fn a_request_begins_with_the_bytes_of_the_one_before_but_for_its_first_row() -> TestResult {
    let (_dir, kb, run) = world("cache")?;
    put(&kb.join("AGENTS.md"), "Be brief.\n")?;
    let said = || {
        stream(json!({"type": "message", "id": "msg", "role": "assistant",
        "status": "completed", "content": [{"type": "output_text", "text": "done"}]}))
    };
    let edit = json!({"path": "src/config.rs", "before": "= 5;", "after": "= 7;"});
    let (base, seen) = serve(vec![
        call("read", json!({"path": "src/config.rs"})),
        call("edit", edit),
        said(),
        said(),
        said(),
        said(),
        said(),
    ])?;
    turn(&kb, &base, ["--session", "s-cache"], "auto")?;
    let resume = ["--resume", "s-cache"];
    turn(&kb, &base, resume, "auto")?;
    turn(&kb, &base, resume, "confirm")?;
    turn(&kb, &base, resume, "confirm")?;
    put(&kb.join("AGENTS.md"), "Be brief. Say less.\n")?;
    turn(&kb, &base, resume, "confirm")?;
    assert!(run.starts_with("run-"));
    let sent = seen.lock().map(|l| l.clone()).unwrap_or_default();
    assert_eq!(sent.len(), 7, "{sent:?}");
    let changed = std::fs::read_to_string(kb.join("src/config.rs"))?;
    assert!(changed.contains("= 7;"), "{changed}");
    let all = sent
        .iter()
        .map(|r| parts(r))
        .collect::<TestResult<Vec<_>>>()?;
    for (n, pair) in all.windows(2).enumerate() {
        let [(before, rest), (after, now)] = pair else {
            continue;
        };
        assert_eq!(
            rest,
            now,
            "what follows the input changed at request {}",
            n + 2
        );
        assert!(rest.contains("\"prompt_cache_key\":\""), "{rest}");
        assert!(!rest.contains("s-cache"));
        // The first resume adds its note to the first row, and an edited
        // instruction file changes it: each of those costs the whole
        // conversation once.
        let breaks = n == 2 || n == 5;
        assert_eq!(!after.starts_with(before), breaks, "request {}", n + 2);
    }
    assert!(!all[2].0.contains(RESUMED) && all[3].0.contains(RESUMED));
    Ok(())
}
