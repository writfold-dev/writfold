//! A guard rule's `kinds` key (#476): one rule file, every host. The
//! decision is the proved `kind_scope_keeps_doubt`; these tests drive it
//! through the hook, `guard check` under the native binding, and the
//! rule file's own checks.
mod support;

use serde_json::{Value, json};
use std::path::Path;
use support::{NOW, TestResult, World, world};
use writfold_kb::guard::check::{Args, run as check};
use writfold_kb::guard::{rule_kinds, rules};
use writfold_kb::hook::{HookEnv, run};

const WRITES: &str = "schema = \"writfold-guard-rule/1\"\nid = \"writes\"\nevent = \"pre-tool-use\"\nkinds = [\"write\"]\npaths = [\"**\", \"!**/*.md\"]\nrequire = [\"run.current\"]\naction = \"deny\"\n";

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

fn env(w: &World) -> HookEnv {
    HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    }
}

fn hooked(w: &World, event: &Value) -> TestResult<String> {
    let out = run("pre-tool-use", &event.to_string(), &env(w));
    if out.stdout.is_empty() {
        return Ok("allow".into());
    }
    let v: Value = serde_json::from_str(&out.stdout)?;
    Ok(v["hookSpecificOutput"]["permissionDecision"]
        .as_str()
        .ok_or("no decision")?
        .into())
}

fn checked(w: &World, event: &Value, harness: &str) -> TestResult<String> {
    let args = Args {
        from_event: Some(event.to_string()),
        harness: Some(harness.into()),
        json: true,
        ..Args::default()
    };
    let v: Value = serde_json::from_str(&check(&args, &env(w)).stdout)?;
    Ok(v["decision"].as_str().ok_or("no decision")?.into())
}

fn call(w: &World, tool: &str, input: Value) -> Value {
    json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": input})
}

#[test]
fn one_rule_file_judges_both_hosts_alike() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/guards/writes.toml"), WRITES)?;
    let code = w.code.display().to_string();
    let file = format!("{code}/src/a.rs");
    // (Claude Code's call, the harness's call, expected decision)
    let session = [
        (
            ("Edit", json!({"file_path": file})),
            ("edit", json!({"subject": file})),
            "deny",
        ),
        (
            ("Write", json!({"file_path": file})),
            ("edit", json!({"subject": file})),
            "deny",
        ),
        (
            ("Write", json!({"file_path": format!("{code}/README.md")})),
            ("edit", json!({"subject": format!("{code}/README.md")})),
            "allow",
        ),
        (
            ("Read", json!({"file_path": file})),
            ("read", json!({"subject": file})),
            "allow",
        ),
        (
            ("Bash", json!({"command": "git status"})),
            ("run", json!({"subject": "git status"})),
            "allow",
        ),
        (("WebFetch", json!({})), ("mail", json!({})), "allow"),
    ];
    for ((tool, input), (native, native_input), expected) in session {
        let by_claude = hooked(&w, &call(&w, tool, input))?;
        let by_native = checked(&w, &call(&w, native, native_input), "native")?;
        assert_eq!(by_claude, expected, "{tool}");
        assert_eq!(by_native, expected, "{native}");
    }
    Ok(())
}

#[test]
fn a_host_that_does_not_report_the_kind_keeps_the_rule() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/guards/writes.toml"), WRITES)?;
    let file = format!("{}/src/a.rs", w.code.display());
    let mut event = call(&w, "patch", json!({"file_path": file}));
    event["writfold_kind"] = json!("file.write");
    // The host's binding reports shell calls only: it did not say.
    event["writfold_reports"] = json!(["shell"]);
    assert_eq!(hooked(&w, &event)?, "deny");
    // Told: the same event with the kind reported is judged by it.
    event["writfold_kind"] = json!("file.read");
    event["writfold_reports"] = json!(["file.read", "file.write"]);
    assert_eq!(hooked(&w, &event)?, "allow");
    Ok(())
}

#[test]
fn the_key_is_checked() {
    let rule = |extra: &str| {
        format!(
            "schema = \"writfold-guard-rule/1\"\nid = \"r\"\nevent = \"pre-tool-use\"\nrequire = [\"run.current\"]\naction = \"deny\"\n{extra}"
        )
    };
    let fault = |extra: &str| match rules::parse(&rule(extra), "r", "r.toml") {
        Ok(_) => String::new(),
        Err(report) => report
            .diagnostics
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
            .join("; "),
    };
    assert!(rules::parse(&rule("kinds = [\"read\", \"spawn\"]\n"), "r", "r.toml").is_ok());
    assert!(fault("kinds = [\"reed\"]\n").contains("unknown kind \"reed\""));
    assert!(fault("kinds = [\"read\", \"read\"]\n").contains("twice"));
    assert!(fault("kinds = [\"shell\"]\ncommands = [\"git push\"]\n").contains("both set"));
    let stop = "schema = \"writfold-guard-rule/1\"\nid = \"r\"\nevent = \"stop\"\nkinds = [\"read\"]\nrequire = [\"run.current\"]\n";
    // A stop rule takes the key as a scope (#754).
    assert!(rules::parse(stop, "r", "r.toml").is_ok());
}

#[test]
fn lint_warns_when_host_tool_names_say_what_kinds_would() -> TestResult {
    let text = |extra: &str| {
        format!(
            "schema = \"writfold-guard-rule/1\"\nid = \"r\"\nevent = \"pre-tool-use\"\n{extra}require = [\"run.current\"]\naction = \"deny\"\n"
        )
    };
    let hint = |t: &str| -> TestResult<Option<String>> {
        let rule = rules::parse(t, "r", "r.toml").map_err(|e| format!("does not parse: {e:?}"))?;
        Ok(rule_kinds::hint(t, "r.toml", &rule).map(|r| {
            r.diagnostics
                .iter()
                .map(|d| d.message.clone())
                .collect::<Vec<_>>()
                .join("; ")
        }))
    };
    let said = hint(&text("tools = [\"Edit\", \"Write\"]\n"))?.ok_or("no warning")?;
    assert!(said.contains("kinds = [\"write\"]"), "{said}");
    assert_eq!(hint(&text("kinds = [\"write\"]\n"))?, None);
    assert_eq!(hint(&text("tools = [\"Edit\", \"Read\"]\n"))?, None);
    assert_eq!(hint(&text("tools = [\"mcp__forge__post\"]\n"))?, None);
    Ok(())
}
