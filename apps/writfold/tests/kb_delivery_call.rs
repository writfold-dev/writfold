//! The delivery guard judges every routed command of a line, through the
//! real binary (#393): with no `unclassified` key, a ready post followed
//! by a second routed post in the same line is refused for the second.
mod own_home;
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;

type Result<T = (), E = Box<dyn std::error::Error>> = std::result::Result<T, E>;
const WRITFOLD: &str = env!("CARGO_BIN_EXE_writfold");
const RUN: &str = "run-20261101T090000Z-a1b2c3";
const READY: &str = "Batching is live in staging.\n\nThe flush is measured next.\n";

struct Root(PathBuf);

impl Drop for Root {
    fn drop(&mut self) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best-effort cleanup of a temp dir"
        )]
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git(kb: &Path, args: &[&str]) -> Result {
    let ok = crate::own_home::command("git")
        .current_dir(kb)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .args(args)
        .status()?
        .success();
    if !ok {
        return Err(format!("git {args:?} failed").into());
    }
    Ok(())
}

/// A KB with one open current run, a route for `gh pr comment` and no
/// `unclassified` key.
fn kb() -> Result<(Root, PathBuf)> {
    let dir = std::env::temp_dir().join(format!("writfold-call-{}", std::process::id()));
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a leftover from an earlier run may not exist"
    )]
    let _ = fs::remove_dir_all(&dir);
    let kb = dir.join("kb");
    fs::create_dir_all(kb.join("inventory/assets"))?;
    fs::create_dir_all(kb.join(format!("runs/{RUN}")))?;
    fs::create_dir_all(kb.join(".writfold/deliveries"))?;
    fs::create_dir_all(dir.join("home"))?;
    fs::write(
        kb.join("inventory/assets/demo.json"),
        "{\"id\": \"demo\", \"kind\": \"service\", \"name\": \"Demo\"}\n",
    )?;
    fs::write(
        kb.join(format!("runs/{RUN}/manifest.json")),
        format!(
            "{{\"run_id\": \"{RUN}\", \"task\": \"t\", \"project\": \"p\", \"mode\": \"authoring\", \"created\": \"2026-11-01T09:00:00Z\", \"state\": \"open\"}}\n"
        ),
    )?;
    fs::write(
        kb.join(".writfold/deliveries/guard.toml"),
        "schema = \"writfold-guard/1\"\nroutes = [\"gh pr comment: mode=pr-comment body=--body,-b file=--body-file,-F\"]\n",
    )?;
    fs::write(
        kb.join(".writfold/deliveries/pr-comment.toml"),
        "schema = \"writfold-delivery-mode/1\"\nmode = \"pr-comment\"\nchecks = [\"paragraphs.bounded\"]\n",
    )?;
    git(&kb, &["init", "-q"])?;
    git(&kb, &["add", "-A"])?;
    git(
        &kb,
        &["-c", "commit.gpgsign=false", "commit", "-q", "-m", "kb"],
    )?;
    fs::create_dir_all(kb.join(".git/writfold"))?;
    fs::write(kb.join(".git/writfold/current-run"), format!("{RUN}\n"))?;
    let root = Root(fs::canonicalize(&dir)?);
    let kb = root.0.join("kb");
    Ok((root, kb))
}

/// Run the binary in `kb` with `stdin`; stdout.
fn writfold(kb: &Path, args: &[&str], stdin: &str) -> Result<String> {
    let mut child = crate::own_home::command(WRITFOLD)
        .args(args)
        .current_dir(kb)
        .env("HOME", kb.join("../home"))
        .env_remove("WRITFOLD_KB")
        .env_remove("CLAUDE_PLUGIN_OPTION_KB_ROOT")
        .env_remove("CLAUDE_PLUGIN_OPTION_POSTURE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or("stdin")?
        .write_all(stdin.as_bytes())?;
    let out = child.wait_with_output()?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The hook's decision for `line` (`allow` when silent) and its reason.
fn decided(kb: &Path, line: &str) -> Result<(String, String)> {
    let event = serde_json::json!({
        "session_id": "s", "cwd": kb.display().to_string(),
        "hook_event_name": "PreToolUse", "tool_name": "Bash",
        "tool_input": {"command": line},
    });
    let out = writfold(kb, &["kb", "hook", "pre-tool-use"], &event.to_string())?;
    if out.is_empty() {
        return Ok(("allow".into(), String::new()));
    }
    let value: Value = serde_json::from_str(&out)?;
    let specific = &value["hookSpecificOutput"];
    let d = specific["permissionDecision"].as_str().ok_or("decision")?;
    let r = specific["permissionDecisionReason"].as_str().unwrap_or("");
    Ok((d.into(), r.into()))
}

#[test]
fn a_second_routed_post_in_one_line_is_judged() -> Result {
    let (_root, kb) = kb()?;
    fs::write(kb.join("ready.md"), READY)?;
    let prepare = ["kb", "deliver", "prepare", "--mode", "pr-comment"];
    writfold(
        &kb,
        &[&prepare[..], &["--from", "ready.md", "--run", RUN]].concat(),
        "",
    )?;
    let id = fs::read_dir(kb.join(format!("runs/{RUN}/deliveries")))?
        .next()
        .ok_or("no candidate")??
        .file_name()
        .to_string_lossy()
        .into_owned();
    writfold(&kb, &["kb", "deliver", "check", &id, "--run", RUN], "")?;
    let ready = "gh pr comment 1 --body-file ready.md";
    assert_eq!(decided(&kb, ready)?.0, "allow", "the ready post alone");
    let (decision, reason) = decided(&kb, &format!("{ready} && gh pr comment 1 --body anything"))?;
    assert_eq!(decision, "deny", "the second post is judged: {reason}");
    assert!(reason.contains("are not a candidate's"), "{reason}");
    Ok(())
}
