//! Integration tests for `#1406` (journal contract), `#920` (wall-clock times,
//! single-stored output, `show SESSION [--calls]`, `/usage` durations), and
//! `#1514` (result failure `class`, question `right`, and every released call's
//! model text/digest on a line).
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use writfold_runtime::testdir::Dir;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn run_agent(kb: &Path, args: &[&str]) -> TestResult<(String, i32)> {
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("HOME", kb.with_file_name("home"))
        .env_remove("XDG_CONFIG_HOME")
        .env("XDG_STATE_HOME", kb.with_file_name("state"))
        .env("TMPDIR", kb.with_file_name("tmp"))
        .env("OPENAI_API_KEY", "not-a-key")
        .current_dir(kb)
        .args(args)
        .output()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let err = String::from_utf8_lossy(&out.stderr);
    let code = out.status.code().unwrap_or(-1);
    if code != 0 {
        return Ok((format!("{text}{err}"), code));
    }
    Ok((text, code))
}

fn init_world(name: &str) -> TestResult<(Dir, PathBuf)> {
    let dir = Dir::new(&format!("jc-{name}"))?;
    for folder in [
        "kb/inventory/assets",
        "kb/src",
        "kb/.writfold/guards",
        "home",
        "tmp",
        "state",
    ] {
        std::fs::create_dir_all(dir.join(folder))?;
    }
    let kb = std::fs::canonicalize(dir.join("kb"))?;
    std::fs::write(kb.join("src/a.rs"), "alpha\ntwice\ntwice\n")?;
    std::fs::write(kb.join("src/b.rs"), "beta\n")?;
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

fn used(input: u64) -> Value {
    json!({"usage": {"input": input, "cached": input / 2, "output": 40, "after": 1}})
}

#[test]
fn journal_contract_cli_and_idempotent_external_append() -> TestResult {
    let (dir, kb) = init_world("cli")?;
    let (plain, code) = run_agent(&kb, &["journal", "--contract"])?;
    assert_eq!(code, 0, "{plain}");
    assert_eq!(plain.trim(), "contract: writes 1, reads 0..=1");

    let (js, code) = run_agent(&kb, &["journal", "--contract", "--json"])?;
    assert_eq!(code, 0, "{js}");
    let v: Value = serde_json::from_str(&js)?;
    assert_eq!(v["writes"], 1);
    assert_eq!(v["reads"]["min"], 0);
    assert_eq!(v["reads"]["max"], 1);

    let file = dir.join("ext.jsonl");
    let file_s = file.display().to_string();
    let (first, code) = run_agent(
        &kb,
        &[
            "journal",
            "--append",
            &file_s,
            "--id",
            "sender-42",
            "--payload",
            r#"{"kind":"answer","ok":true}"#,
        ],
    )?;
    assert_eq!(code, 0, "{first}");
    assert_eq!(first.trim(), "sender-42 recorded");
    let after_first = std::fs::read(&file)?;

    let (second, code) = run_agent(
        &kb,
        &[
            "journal",
            "--append",
            &file_s,
            "--id",
            "sender-42",
            "--payload",
            r#"{"kind":"answer","ok":true}"#,
        ],
    )?;
    assert_eq!(code, 0, "{second}");
    assert_eq!(second.trim(), "sender-42 already recorded");
    assert_eq!(
        std::fs::read(&file)?,
        after_first,
        "repeat id must not append duplicate bytes"
    );
    Ok(())
}

fn assert_seq_and_at(raw: &str, unique: &str) -> TestResult {
    let mut seqs = Vec::new();
    let mut at_kinds = Vec::new();
    for line in raw.lines() {
        let v: Value = serde_json::from_str(line)?;
        seqs.push(v["seq"].as_u64());
        if v.get("at").and_then(Value::as_str).is_some()
            && let Some(obj) = v["applied"].as_object()
            && let Some((k, _)) = obj.iter().next()
        {
            at_kinds.push(k.clone());
        }
    }
    let expected: Vec<Option<u64>> = (1..=seqs.len() as u64).map(Some).collect();
    assert_eq!(
        seqs, expected,
        "every line must have consecutive 1-based seq"
    );
    for required_kind in ["prompt", "calls", "returned", "usage", "done"] {
        assert!(
            at_kinds.iter().any(|k| k == required_kind),
            "missing `at` on {required_kind}: {at_kinds:?}"
        );
    }
    if writfold_runtime::contain::available() {
        let returned_lines: Vec<&str> =
            raw.lines().filter(|l| l.contains("\"returned\"")).collect();
        assert!(
            returned_lines
                .iter()
                .any(|l| l.contains("\"chunks_digest\":\"sha256:") && !l.contains(unique)),
            "returned line should reference chunks_digest without repeating output:\n{returned_lines:#?}"
        );
    }
    Ok(())
}

#[test]
fn show_session_transcript_calls_durations_and_single_stored_output() -> TestResult {
    let (dir, kb) = init_world("show-transcript")?;
    let unique = "SINGLE_STORE_MARKER_920_ABCDEF";
    let script = json!({
        "prompt": "Read src/a.rs and run echo.",
        "turns": [
            [
                used(800),
                call("read", "read", "src/a.rs", Value::Null),
                call("run", "shell", &format!("echo {unique}"), json!({})),
            ],
            [used(1000), {"text": "Finished reading and running."}, "done"],
        ],
    });
    let script_path = dir.join("script.json");
    std::fs::write(&script_path, script.to_string())?;
    let (out, code) = run_agent(
        &kb,
        &[
            "--kb",
            ".",
            "--session",
            "s-show",
            "--script",
            &script_path.display().to_string(),
        ],
    )?;
    assert_eq!(code, 0, "{out}");

    let journal_path = kb.join(".git/writfold/journal/session-s-show.jsonl");
    let raw = std::fs::read_to_string(&journal_path)?;
    let raw_bytes = raw.as_bytes().to_vec();
    assert_seq_and_at(&raw, unique)?;

    let (transcript, code) = run_agent(&kb, &["show", "s-show", "--kb", "."])?;
    assert_eq!(code, 0, "{transcript}");
    assert!(
        transcript.contains("Read src/a.rs and run echo."),
        "{transcript}"
    );
    assert!(
        transcript.contains("Finished reading and running."),
        "{transcript}"
    );
    assert!(transcript.contains("status: settled"), "{transcript}");
    assert!(transcript.contains("duration:"), "{transcript}");
    assert_eq!(
        std::fs::read(&journal_path)?,
        raw_bytes,
        "show must be read-only"
    );

    let (with_calls, code) = run_agent(&kb, &["show", "s-show", "--calls", "--kb", "."])?;
    assert_eq!(code, 0, "{with_calls}");
    assert!(with_calls.contains("call #"), "{with_calls}");
    assert!(with_calls.contains("# coverage="), "{with_calls}");
    assert!(with_calls.contains("class="), "{with_calls}");

    let (usage_out, code) = run_agent(
        &kb,
        &["--kb", ".", "--prompt", "/usage", "--session", "s-show"],
    )?;
    assert_eq!(code, 0, "{usage_out}");
    assert!(usage_out.contains("duration:"), "{usage_out}");
    Ok(())
}

fn acceptance_1514_script() -> Value {
    json!({
        "prompt": "Exercise every tool and end.",
        "turns": [
            [
                used(1000),
                call("read", "read", "src/a.rs", Value::Null),
                call("read", "read", "src/missing.rs", Value::Null),
                call("search", "read", "alpha", json!({"pattern": "alpha"})),
                call("kb", "kb", "runs", Value::Null),
                call("edit", "write", "src/a.rs", json!({"before": "alpha", "after": "ALPHA"})),
                call("edit", "write", "src/a.rs", json!({"before": "nope", "after": "x"})),
                call("edit", "write", "src/a.rs", json!({"before": "twice", "after": "x"})),
                call("edit", "write", "src/b.rs", json!({"before": "beta", "after": "BETA"})),
                call("run", "shell", "exit 2", json!({})),
                call("run", "shell", "echo hi", json!({"outside": true, "why": "test"})),
                call("ask", "ask", "Continue?", json!({"options": [{"label": "yes", "note": "go"}]})),
                call("spawn", "spawn", "scout", json!({"task": "Read src/b.rs and report."})),
                call("spawn", "spawn", "bad", json!({})),
                call("mail", "mail", "main/nobody", json!({"text": "hello"})),
                call("worktree", "worktree", "feat-x", json!({"branch": "feat-x", "why": "isolate"})),
            ],
            [used(1400), {"text": "All ends exercised."}, "done"],
        ],
        "children": {
            "1": [
                [used(300), call("read", "read", "src/b.rs", Value::Null)],
                [used(400), {"text": "Child report for src/b.rs."}, "done"],
            ],
        },
    })
}

fn assert_every_release_recorded(parsed: &[Value]) {
    let released_calls: Vec<u64> = parsed
        .iter()
        .filter_map(|v| v["released"]["call"].as_u64())
        .collect();
    assert!(released_calls.len() >= 15, "got {}", released_calls.len());
    for call_id in &released_calls {
        let has_returned = parsed.iter().any(|v| {
            let ret = &v["applied"]["returned"];
            ret["call"].as_u64() == Some(*call_id)
                && ret["class"].is_string()
                && (ret["outcome"]["text"].is_string()
                    || (ret["outcome"]["chunks_digest"].is_string()
                        && ret["outcome"]["text_digest"].is_string()))
        });
        let has_given = parsed.iter().any(|v| {
            let g = &v["given"];
            g["call"].as_u64() == Some(*call_id)
                && g["text_digest"].is_string()
                && (g["text"].is_string() || g["refused"].is_string())
        });
        assert!(
            has_returned || has_given,
            "released call {call_id} has neither returned nor given text/digest!"
        );
    }
}

fn assert_1514_counts(kb: &Path) -> TestResult {
    let (count_json, code) = run_agent(
        kb,
        &[
            "sessions",
            "count",
            "--session",
            "s-1514",
            "--kb",
            ".",
            "--json",
        ],
    )?;
    assert_eq!(code, 0, "{count_json}");
    let counted: Value = serde_json::from_str(&count_json)?;
    assert!(counted["sandbox_refusals"].is_number(), "{counted}");
    assert_eq!(counted["tools"]["read"]["failures"]["not there"], 1);
    assert_eq!(counted["tools"]["edit"]["failures"]["edit: no match"], 1);
    assert_eq!(
        counted["tools"]["edit"]["failures"]["edit: more than one match"],
        1
    );
    assert_eq!(counted["tools"]["edit"]["failures"]["refused by a rule"], 1);
    Ok(())
}

/// `#1514` acceptance test: runs calls of each tool to each of its ends and
/// verifies that EVERY `released` call has a journal line holding the model's
/// text or its digest.
#[test]
fn every_released_call_across_tools_and_outcomes_has_model_text_or_digest() -> TestResult {
    let (dir, kb) = init_world("1514-acceptance")?;
    let rule = concat!(
        "schema = \"writfold-guard-rule/1\"\n",
        "id = \"deny-b-edit\"\n",
        "event = \"pre-tool-use\"\n",
        "tools = [\"edit\"]\n",
        "paths = [\"src/b.rs\"]\n",
        "require = [\"never\"]\n",
        "action = \"deny\"\n",
        "description = \"src/b.rs is frozen by policy\"\n",
    );
    std::fs::write(kb.join(".writfold/guards/deny-b-edit.toml"), rule)?;

    let script_path = dir.join("script-1514.json");
    std::fs::write(&script_path, acceptance_1514_script().to_string())?;
    let (out, code) = run_agent(
        &kb,
        &[
            "--kb",
            ".",
            "--session",
            "s-1514",
            "--script",
            &script_path.display().to_string(),
        ],
    )?;
    assert_eq!(code, 0, "{out}");

    let raw = std::fs::read_to_string(kb.join(".git/writfold/journal/session-s-1514.jsonl"))?;
    let parsed: Vec<Value> = raw
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    assert_every_release_recorded(&parsed);

    let classes: Vec<&str> = parsed
        .iter()
        .filter_map(|v| {
            v["applied"]["returned"]["class"]
                .as_str()
                .or_else(|| v["given"]["class"].as_str())
        })
        .collect();
    for expected in [
        "ok",
        "not_found",
        "edit_no_match",
        "edit_ambiguous",
        "refused_rule",
    ] {
        assert!(
            classes.contains(&expected),
            "missing {expected:?} in {classes:?}"
        );
    }
    assert!(parsed.iter().any(|v| {
        v["given"]["text"]
            .as_str()
            .is_some_and(|t| t.contains("Child report for src/b.rs."))
    }));

    assert_1514_counts(&kb)
}
