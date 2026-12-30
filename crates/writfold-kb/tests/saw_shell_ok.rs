//! `saw:shell.ok:<words>` passing-command witness (#1635):
//! - a failing command (`exit = 1`) satisfies `saw:shell:<words>` and does NOT
//!   satisfy `saw:shell.ok:<words>`;
//! - an exit-0 command (`exit = 0`) satisfies both;
//! - a legacy ledger line with no `exit` field satisfies `saw:shell:<words>`
//!   and does NOT satisfy `saw:shell.ok:<words>`.
mod support;

use serde_json::json;
use support::{NOW, TestResult, World, indexed, world};
use writfold_kb::guard::check::{Args, run as check_run};
use writfold_kb::guard::record::run as record_run;
use writfold_kb::hook::{HookEnv, run as hook_run};

const RULE_OK: &str = "schema = \"writfold-guard-rule/1\"\n\
    id = \"tests-pass\"\n\
    event = \"pre-tool-use\"\n\
    commands = [\"git commit\"]\n\
    require = [\"saw:shell.ok:make test\"]\n\
    action = \"deny\"\n";

const RULE_PLAIN: &str = "schema = \"writfold-guard-rule/1\"\n\
    id = \"tests-ran\"\n\
    event = \"pre-tool-use\"\n\
    commands = [\"git push\"]\n\
    require = [\"saw:shell:make test\"]\n\
    action = \"deny\"\n";

fn env(w: &World) -> HookEnv {
    HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    }
}

fn setup() -> TestResult<World> {
    let w = world(&[])?;
    let guards = w.kb.join(".writfold/guards");
    std::fs::create_dir_all(&guards)?;
    std::fs::write(guards.join("tests-pass.toml"), RULE_OK)?;
    std::fs::write(guards.join("tests-ran.toml"), RULE_PLAIN)?;
    indexed(&w)?;
    Ok(w)
}

fn check_cmd(w: &World, session: &str, cmd: &str) -> (u8, String) {
    let args = Args {
        kind: Some("shell".into()),
        command: Some(cmd.into()),
        session: Some(session.into()),
        cwd: Some(w.code.display().to_string()),
        ..Args::default()
    };
    let out = check_run(&args, &env(w));
    (out.exit, out.stdout + &out.stderr)
}

fn record_cmd(w: &World, session: &str, cmd: &str, exit: Option<&str>) -> u8 {
    let args = Args {
        kind: Some("shell".into()),
        command: Some(cmd.into()),
        session: Some(session.into()),
        cwd: Some(w.code.display().to_string()),
        exit: exit.map(str::to_owned),
        ..Args::default()
    };
    record_run(&args, &env(w)).exit
}

#[test]
fn failing_command_meets_shell_but_refuses_shell_ok() -> TestResult {
    let w = setup()?;
    // 1. Failing command (exit 1): meets `saw:shell:`, refuses `saw:shell.ok:`.
    assert_eq!(record_cmd(&w, "s-fail", "make test", Some("1")), 0);
    let (push_exit, push_out) = check_cmd(&w, "s-fail", "git push");
    assert_eq!(push_exit, 0, "saw:shell: should accept exit 1: {push_out}");
    let (commit_exit, commit_out) = check_cmd(&w, "s-fail", "git commit -m x");
    assert_eq!(
        commit_exit, 3,
        "saw:shell.ok: must refuse exit 1: {commit_out}"
    );
    assert!(
        commit_out.contains("exited 1"),
        "refusal should name exit code: {commit_out}"
    );

    // 2. Passing command (exit 0): satisfies both.
    assert_eq!(record_cmd(&w, "s-fail", "make test", Some("0")), 0);
    let (commit_exit2, commit_out2) = check_cmd(&w, "s-fail", "git commit -m x");
    assert_eq!(
        commit_exit2, 0,
        "saw:shell.ok: should accept exit 0: {commit_out2}"
    );
    Ok(())
}

#[test]
fn legacy_ledger_line_without_exit_meets_shell_but_refuses_shell_ok() -> TestResult {
    let w = setup()?;
    let ledger_dir = w.kb.join(".git/writfold/sessions");
    std::fs::create_dir_all(&ledger_dir)?;
    let legacy = json!({
        "schema": "writfold-session-event/1",
        "at": "2026-12-01T00:00:00Z",
        "session": "s-legacy",
        "actor": "main",
        "actor_type": "main",
        "event": "post-tool",
        "kind": "shell",
        "tool": "Bash",
        "subject": "make test",
        "path": null,
        "digest": null,
        "via": "hook:claude-code"
    });
    std::fs::write(ledger_dir.join("s-legacy.jsonl"), format!("{legacy}\n"))?;

    let (push_exit, push_out) = check_cmd(&w, "s-legacy", "git push");
    assert_eq!(
        push_exit, 0,
        "legacy line should still meet saw:shell:: {push_out}"
    );
    let (commit_exit, commit_out) = check_cmd(&w, "s-legacy", "git commit -m x");
    assert_eq!(
        commit_exit, 3,
        "legacy line without exit must not meet saw:shell.ok:: {commit_out}"
    );
    assert!(
        commit_out.contains("without an exit status"),
        "refusal should explain missing exit: {commit_out}"
    );
    Ok(())
}

#[test]
fn claude_code_post_tool_use_records_zero_exit_and_satisfies_shell_ok() -> TestResult {
    let w = setup()?;
    let post = json!({
        "session_id": "s-cc",
        "cwd": w.code.display().to_string(),
        "hook_event_name": "PostToolUse",
        "tool_name": "Bash",
        "tool_input": {"command": "make test"},
        "tool_response": {"stdout": "ok\n", "stderr": "", "interrupted": false}
    });
    hook_run("post-tool-use", &post.to_string(), &env(&w));

    let (commit_exit, commit_out) = check_cmd(&w, "s-cc", "git commit -m x");
    assert_eq!(
        commit_exit, 0,
        "Claude Code PostToolUse (success) should satisfy saw:shell.ok:: {commit_out}"
    );
    Ok(())
}
