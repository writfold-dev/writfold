//! The Claude Code plugin's hooks through the real binary and the plugin's
//! own `hooks.json` commands: a KB brief when everything is present, and
//! exit 0 with empty stdout for every missing piece (no binary on PATH, no
//! KB, no Git, unreadable input, no event).
mod own_home;
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

type Result<T = (), E = Box<dyn std::error::Error>> = std::result::Result<T, E>;
const WRITFOLD: &str = env!("CARGO_BIN_EXE_writfold");

struct Root(PathBuf);

impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn root(name: &str) -> Result<Root> {
    let dir = std::env::temp_dir().join(format!("writfold-hook-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("home"))?;
    fs::create_dir_all(dir.join("empty-path"))?;
    Ok(Root(fs::canonicalize(dir)?))
}

/// A one-asset KB, committed.
fn kb(root: &Path) -> Result<PathBuf> {
    let kb = root.join("kb");
    fs::create_dir_all(kb.join("inventory/assets"))?;
    fs::write(
        kb.join("inventory/assets/demo.json"),
        "{\"id\": \"demo\", \"kind\": \"service\", \"name\": \"Demo\"}\n",
    )?;
    for args in [
        &["init", "-q"][..],
        &["add", "-A"],
        &["-c", "commit.gpgsign=false", "commit", "-q", "-m", "kb"],
    ] {
        let ok = crate::own_home::command("git")
            .current_dir(&kb)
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
    }
    Ok(kb)
}

/// Run `program args` in `root` with a clean KB environment and `stdin`.
fn run(
    root: &Path,
    program: &str,
    args: &[&str],
    env: &[(&str, &str)],
    stdin: &str,
) -> Result<Output> {
    let mut command = crate::own_home::command(program);
    command
        .args(args)
        .current_dir(root)
        .env("HOME", root.join("home"))
        .env("XDG_CONFIG_HOME", root.join("home"))
        .env_remove("WRITFOLD_KB")
        .env_remove("CLAUDE_PLUGIN_OPTION_KB_ROOT")
        // A first index build can pass the session-start limit on a busy disk
        // (#1101); a test about the limit sets its own.
        .env("WRITFOLD_HOOK_DEADLINE_MS", "600000")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in env {
        command.env(key, value);
    }
    let mut child = command.spawn()?;
    // A hook that exits before reading its input (the `command -v` guard
    // when writfold is absent) closes the pipe; hosts tolerate that, so the
    // test does too. Any other write error still fails.
    match child
        .stdin
        .take()
        .ok_or("stdin")?
        .write_all(stdin.as_bytes())
    {
        Err(error) if error.kind() != std::io::ErrorKind::BrokenPipe => return Err(error.into()),
        _ => {}
    }
    Ok(child.wait_with_output()?)
}

fn silent(output: &Output, why: &str) -> Result {
    if output.status.code() != Some(0) || !output.stdout.is_empty() {
        return Err(format!(
            "{why}: exit {:?}, stdout {:?}",
            output.status.code(),
            String::from_utf8_lossy(&output.stdout)
        )
        .into());
    }
    Ok(())
}

fn context(output: &Output) -> Result<String> {
    let value: Value = serde_json::from_slice(&output.stdout)?;
    Ok(value["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .ok_or("no additionalContext")?
        .to_owned())
}

#[test]
fn binary_hooks_fail_silently() -> Result {
    let r = root("binary")?;
    let start = format!("{{\"session_id\": \"s\", \"cwd\": \"{}\"}}", r.0.display());
    let hook =
        |args: &[&str], env: &[(&str, &str)], stdin: &str| run(&r.0, WRITFOLD, args, env, stdin);
    silent(&hook(&["kb", "hook"], &[], "{}")?, "no event")?;
    silent(
        &hook(&["kb", "hook", "session-start"], &[], "")?,
        "no input",
    )?;
    silent(
        &hook(&["kb", "hook", "session-start"], &[], &start)?,
        "no KB",
    )?;
    let nowhere = r.0.join("nowhere").display().to_string();
    let option = [("CLAUDE_PLUGIN_OPTION_KB_ROOT", nowhere.as_str())];
    silent(
        &hook(&["kb", "hook", "session-start"], &option, &start)?,
        "KB option names no KB",
    )?;
    let kb = kb(&r.0)?.display().to_string();
    let option = [("CLAUDE_PLUGIN_OPTION_KB_ROOT", kb.as_str())];
    let no_git = [option[0], ("WRITFOLD_GIT", "/nonexistent/git")];
    silent(
        &hook(&["kb", "hook", "session-start"], &no_git, &start)?,
        "no Git",
    )?;
    let stop = "{\"session_id\": \"s\", \"last_assistant_message\": \"done\"}";
    silent(&hook(&["kb", "hook", "stop"], &option, stop)?, "stop")?;
    assert!(Path::new(&kb).join(".git/writfold/drafts/s.json").is_file());
    let started = hook(&["kb", "hook", "session-start"], &option, &start)?;
    assert_eq!(started.status.code(), Some(0));
    let text = context(&started)?;
    assert!(text.starts_with("Writfold KB brief"), "{text}");
    assert!(text.contains("draft s "), "{text}");
    // After a compaction only a plan position is injected; with no current
    // run there is none, so nothing is printed.
    let compact = format!(
        "{{\"session_id\": \"s\", \"source\": \"compact\", \"cwd\": \"{}\"}}",
        r.0.display()
    );
    silent(
        &hook(&["kb", "hook", "session-start"], &option, &compact)?,
        "compact with no plan",
    )?;
    Ok(())
}

/// The PreToolUse command off by default, then configured and denying.
fn pre_tool_use_guard(dir: &Path, kb: &str, with: &str, command: &str, event: &str) -> Result {
    // Off by default: a KB with no guard configuration allows a
    // publishing command by printing nothing.
    let post = format!(
        "{{\"cwd\": \"{kb}\", \"hook_event_name\": \"PreToolUse\", \"tool_name\": \"Bash\", \"tool_input\": {{\"command\": \"gh pr comment 1 --body x\"}}}}"
    );
    let output = run(dir, "/bin/sh", &["-c", command], &[("PATH", with)], &post)?;
    silent(&output, "PreToolUse with no guard configured")?;
    assert!(output.stderr.is_empty(), "{event}");
    // Configured: the same command is denied (no run, no candidate).
    let guard = Path::new(kb).join(".writfold/deliveries");
    fs::create_dir_all(&guard)?;
    fs::write(
        guard.join("guard.toml"),
        "schema = \"writfold-guard/1\"\ncommands = [\"gh pr comment\"]\n",
    )?;
    let output = run(dir, "/bin/sh", &["-c", command], &[("PATH", with)], &post)?;
    assert_eq!(output.status.code(), Some(0), "{event}");
    let decision: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(
        decision["hookSpecificOutput"]["permissionDecision"], "deny",
        "{decision}"
    );
    fs::remove_dir_all(Path::new(kb).join(".writfold"))?;
    Ok(())
}

/// The commands in the plugin's `hooks.json`, run as Claude Code runs a
/// shell-form hook (`sh -c`).
#[test]
fn plugin_commands_need_nothing_but_the_binary() -> Result {
    let r = root("plugin")?;
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/writfold/hooks/hooks.json");
    let config: Value = serde_json::from_str(&fs::read_to_string(file)?)?;
    let events = config["hooks"].as_object().ok_or("hooks object")?;
    let names: Vec<&String> = events.keys().collect();
    assert_eq!(
        names,
        [
            "Interrupt",
            "PostCompact",
            "PostToolUse",
            "PostToolUseFailure",
            "PreCompact",
            "PreToolUse",
            "SessionEnd",
            "SessionStart",
            "Stop",
            "SubagentStart",
            "SubagentStop",
            "UserPromptSubmit"
        ]
    );
    let bin = r.0.join("bin");
    fs::create_dir_all(&bin)?;
    std::os::unix::fs::symlink(WRITFOLD, bin.join("writfold"))?;
    let kb = kb(&r.0)?.display().to_string();
    built(&r.0, &kb)?;
    let start = format!("{{\"session_id\": \"s\", \"cwd\": \"{kb}\"}}");
    let empty = r.0.join("empty-path").display().to_string();
    let with = format!("{}:/usr/bin:/bin", bin.display());
    for (event, groups) in events {
        let command = groups[0]["hooks"][0]["command"].as_str().ok_or("command")?;
        let without = run(
            &r.0,
            "/bin/sh",
            &["-c", command],
            &[("PATH", &empty)],
            &start,
        )?;
        // SessionStart alone speaks, to the operator (#718).
        if event == "SessionStart" {
            let said: Value = serde_json::from_slice(&without.stdout)?;
            assert!(said["systemMessage"].is_string(), "{said}");
        } else {
            silent(&without, &format!("{event} without writfold on PATH"))?;
        }
        let present = run(
            &r.0,
            "/bin/sh",
            &["-c", command],
            &[("PATH", &with)],
            &start,
        )?;
        assert_eq!(present.status.code(), Some(0), "{event}");
        if event == "SessionStart" {
            assert!(context(&present)?.contains("kb="), "{event}");
        }
        if event == "PreToolUse" {
            pre_tool_use_guard(&r.0, &kb, &with, command, event)?;
        }
    }
    Ok(())
}

/// Build the index with the command a hook names: a hook builds none
/// (#1226).
fn built(dir: &Path, kb: &str) -> Result {
    let out = run(dir, WRITFOLD, &["kb", "brief", "--kb", kb], &[], "")?;
    assert!(matches!(out.status.code(), Some(0 | 2)), "{out:?}");
    Ok(())
}

/// Guard rules through the binary: the plugin's widened PreToolUse
/// matcher, a denial naming what is owed, and the Stop nudge once.
#[test]
fn guard_rules_through_the_binary() -> Result {
    let r = root("rules")?;
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/writfold/hooks/hooks.json");
    let config: Value = serde_json::from_str(&fs::read_to_string(file)?)?;
    assert_eq!(
        config["hooks"]["PreToolUse"][0]["matcher"],
        "^(Bash|Edit|Write|MultiEdit|NotebookEdit|Read|Skill|Task|Agent|mcp__.*)$"
    );
    let kb = kb(&r.0)?;
    let option = kb.display().to_string();
    built(&r.0, &option)?;
    let env = [("CLAUDE_PLUGIN_OPTION_KB_ROOT", option.as_str())];
    let hook = |event: &str, stdin: &str| run(&r.0, WRITFOLD, &["kb", "hook", event], &env, stdin);
    let edit = format!(
        "{{\"session_id\": \"s\", \"cwd\": \"{option}\", \"hook_event_name\": \"PreToolUse\", \"tool_name\": \"Edit\", \"tool_input\": {{\"file_path\": \"a\"}}}}"
    );
    silent(&hook("pre-tool-use", &edit)?, "Edit with no rule")?;
    let rules = kb.join(".writfold/guards");
    fs::create_dir_all(&rules)?;
    fs::write(
        rules.join("edit-in-a-run.toml"),
        "schema = \"writfold-guard-rule/1\"\nid = \"edit-in-a-run\"\nevent = \"pre-tool-use\"\ntools = [\"Edit\"]\nrequire = [\"run.current\"]\naction = \"deny\"\n",
    )?;
    fs::write(
        rules.join("record-a-run.toml"),
        "schema = \"writfold-guard-rule/1\"\nid = \"record-a-run\"\nevent = \"stop\"\nrequire = [\"run.current\"]\ndescription = \"work inside a KB run\"\n",
    )?;
    let output = hook("pre-tool-use", &edit)?;
    assert_eq!(output.status.code(), Some(0));
    let decision: Value = serde_json::from_slice(&output.stdout)?;
    let specific = &decision["hookSpecificOutput"];
    assert_eq!(specific["permissionDecision"], "deny", "{decision}");
    let reason = specific["permissionDecisionReason"].as_str().unwrap_or("");
    assert!(
        reason.starts_with("writfold guard rule edit-in-a-run (a guard, not enforcement)")
            && reason.contains("no current KB run"),
        "{reason}"
    );
    let stop = format!(
        "{{\"session_id\": \"s\", \"cwd\": \"{option}\", \"hook_event_name\": \"Stop\", \"stop_hook_active\": false, \"last_assistant_message\": \"done\"}}"
    );
    let first = hook("stop", &stop)?;
    assert_eq!(first.status.code(), Some(0));
    assert!(context(&first)?.contains("work inside a KB run"));
    silent(&hook("stop", &stop)?, "a second stop in one session")?;
    Ok(())
}

#[test]
fn session_start_past_its_deadline_says_the_index_is_not_built_yet() -> Result {
    let r = root("deadline")?;
    let kb = kb(&r.0)?.display().to_string();
    let start = format!("{{\"session_id\": \"s\", \"cwd\": \"{kb}\"}}");
    // A zero deadline stands in for a brief slower than the hook may wait.
    let env = [
        ("CLAUDE_PLUGIN_OPTION_KB_ROOT", kb.as_str()),
        ("WRITFOLD_HOOK_DEADLINE_MS", "0"),
    ];
    let out = run(
        &r.0,
        WRITFOLD,
        &["kb", "hook", "session-start"],
        &env,
        &start,
    )?;
    assert_eq!(out.status.code(), Some(0));
    let said = context(&out)?;
    assert!(
        said.contains("the brief was not read in time: run writfold kb brief")
            || said.contains(
                "Git did not answer in time, so the brief was not read: run writfold kb brief"
            ),
        "{said}"
    );
    assert!(!said.contains("Writfold KB brief"), "{said}");
    // With time, and no index: a hook builds none (#1226) and says so.
    let env = [("CLAUDE_PLUGIN_OPTION_KB_ROOT", kb.as_str())];
    let hook = || {
        run(
            &r.0,
            WRITFOLD,
            &["kb", "hook", "session-start"],
            &env,
            &start,
        )
    };
    let said = context(&hook()?)?;
    assert!(
        said.contains(
            "Writfold KB brief: not read, there is no index yet, and a hook builds none: \
             `writfold kb brief` to look"
        ),
        "{said}"
    );
    // The command it names builds the index, and the brief is injected.
    let built = run(
        &r.0,
        WRITFOLD,
        &["kb", "brief", "--kb", kb.as_str()],
        &[],
        "",
    )?;
    assert!(matches!(built.status.code(), Some(0 | 2)), "{built:?}");
    let said = context(&hook()?)?;
    assert!(
        said.contains("Writfold KB brief (`writfold kb brief`)") && !said.contains("not read"),
        "{said}"
    );
    Ok(())
}
