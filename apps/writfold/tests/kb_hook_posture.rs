//! The guard site's posture through the real binary and the plugin's own
//! PreToolUse command (#184, #1344): under a closed posture it asks or
//! refuses when writfold is off PATH or ends without a decision, while the
//! default one passes; and an event not decided by the deadline gets the
//! posture's decision.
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
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best-effort cleanup of a temp dir"
        )]
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn root(name: &str) -> Result<Root> {
    let dir = std::env::temp_dir().join(format!("writfold-posture-{name}-{}", std::process::id()));
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a leftover from an earlier run may not exist"
    )]
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("home"))?;
    fs::create_dir_all(dir.join("empty-path"))?;
    fs::create_dir_all(dir.join("kb/inventory/assets"))?;
    Ok(Root(fs::canonicalize(dir)?))
}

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
        .env_remove("WRITFOLD_KB")
        .env_remove("CLAUDE_PLUGIN_OPTION_KB_ROOT")
        .env_remove("CLAUDE_PLUGIN_OPTION_POSTURE")
        .env_remove("WRITFOLD_HOOK_DEADLINE_MS")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in env {
        command.env(key, value);
    }
    let mut child = command.spawn()?;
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

fn shim() -> Result<String> {
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/writfold/hooks/hooks.json");
    let config: Value = serde_json::from_str(&fs::read_to_string(file)?)?;
    let command = config["hooks"]["PreToolUse"][0]["hooks"][0]["command"]
        .as_str()
        .ok_or("command")?;
    Ok(command.to_owned())
}

fn event(r: &Root) -> String {
    format!(
        "{{\"session_id\": \"s\", \"cwd\": \"{}\", \"hook_event_name\": \"PreToolUse\", \"tool_name\": \"Bash\", \"tool_input\": {{\"command\": \"git status\"}}}}",
        r.0.join("kb").display()
    )
}

/// A PATH of its own: the shell's helpers the command calls, and the
/// `writfold` given, as a script.
fn path(r: &Root, name: &str, helpers: &[&str], writfold: Option<&str>) -> Result<String> {
    use std::os::unix::fs::PermissionsExt;
    let dir = r.0.join(name);
    fs::create_dir_all(&dir)?;
    for helper in helpers {
        std::os::unix::fs::symlink(Path::new("/usr/bin").join(helper), dir.join(helper))?;
    }
    if let Some(script) = writfold {
        let file = dir.join("writfold");
        fs::write(&file, format!("#!/bin/sh\n{script}\n"))?;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755))?;
    }
    Ok(dir.display().to_string())
}

/// What the PreToolUse command came to under `posture`: its status, what it
/// told the host and what it said.
fn ran(r: &Root, command: &str, path: &str, posture: &str) -> Result<(i32, String, String)> {
    let mut env = vec![("PATH", path)];
    if !posture.is_empty() {
        env.push(("CLAUDE_PLUGIN_OPTION_POSTURE", posture));
    }
    let out = run(&r.0, "/bin/sh", &["-c", command], &env, &event(r))?;
    Ok((
        out.status.code().ok_or("no status")?,
        String::from_utf8(out.stdout)?,
        String::from_utf8(out.stderr)?,
    ))
}

/// The reason of an answer that decides `want` (`ask` or `deny`).
fn answered(stdout: &str, want: &str) -> Result<String> {
    let value: Value = serde_json::from_str(stdout)?;
    let out = &value["hookSpecificOutput"];
    assert_eq!(out["permissionDecision"], want, "{stdout}");
    Ok(out["permissionDecisionReason"]
        .as_str()
        .ok_or("reason")?
        .to_owned())
}

#[test]
fn without_the_binary_the_command_passes_asks_or_refuses() -> Result {
    let r = root("shim")?;
    let command = shim()?;
    let empty = path(&r, "empty", &[], None)?;
    for posture in ["", "open"] {
        let (status, told, said) = ran(&r, &command, &empty, posture)?;
        assert_eq!((status, told.as_str(), said.as_str()), (0, "", ""));
    }
    // What is not `ask` is written as `deny`, and only as that.
    for (posture, word) in [("ask", "ask"), ("deny", "deny"), ("De\"ny", "deny")] {
        let (status, told, said) = ran(&r, &command, &empty, posture)?;
        assert_eq!((status, said.as_str()), (0, ""), "{posture}");
        let words = answered(&told, word)?;
        assert!(words.contains(&format!("posture={word}")), "{words}");
        assert!(
            words.contains("not on PATH") && words.contains("install.sh"),
            "{words}"
        );
        assert!(words.contains("/plugin"), "{words}");
    }
    Ok(())
}

/// An answer that cannot be printed still blocks: the call is not let
/// through because the way to refuse it failed. So does a decision of the
/// hook itself that cannot be passed on.
#[test]
fn an_answer_that_cannot_be_printed_ends_with_status_2() -> Result {
    let r = root("closed")?;
    let command = format!("exec >&-; {}", shim()?);
    let empty = path(&r, "empty", &[], None)?;
    let crashes = path(&r, "crash", &["timeout"], Some("exit 101"))?;
    let decides = path(&r, "well", &["timeout"], Some("echo '{}'"))?;
    for posture in ["ask", "deny"] {
        for with in [&empty, &crashes, &decides] {
            assert_eq!(ran(&r, &command, with, posture)?.0, 2, "{with} {posture}");
        }
    }
    Ok(())
}

/// A hook that ends without a decision (#1344): killed, crashed or past its
/// time. `deny` refuses, `ask` asks, `open` is as before; what a hook that
/// did decide says is passed on unchanged. With no `timeout` on the host the
/// command runs the hook without it.
#[test]
fn a_hook_that_died_is_refused_or_asked_about() -> Result {
    let r = root("died")?;
    // One second for nine, so that the hook that hangs is soon ended.
    let command = shim()?.replace("-s KILL 9", "-s KILL 1");
    let helpers = ["timeout", "sleep"];
    let died = [
        ("crash", "exit 101", "ended with status 101"),
        ("kill", "kill -9 $$", "was killed"),
        ("half", "printf '{\"half'; exit 1", "ended with status 1"),
        ("hang", "exec sleep 30", "no answer in 9 s or was killed"),
    ];
    for (name, script, why) in died {
        let with = path(&r, name, &helpers, Some(script))?;
        for posture in ["deny", "ask"] {
            let (status, told, said) = ran(&r, &command, &with, posture)?;
            assert_eq!(status, 0, "{name}: {said}");
            let words = answered(&told, posture)?;
            assert!(words.contains(why), "{name}: {words}");
            assert!(
                words.contains("run the call again") && words.contains("/plugin"),
                "{words}"
            );
        }
    }
    let open = path(&r, "open", &helpers, Some("exit 101"))?;
    assert_eq!(ran(&r, &command, &open, "")?.0, 101);
    // Without the helper: nothing is refused for the lack of it.
    for (name, helpers) in [("with", &helpers[..]), ("bare", &[][..])] {
        let decides = "printf '%s\\n' '{\"decided\":1}'; echo noted >&2";
        let well = path(&r, &format!("{name}-well"), helpers, Some(decides))?;
        let refuses = "echo no >&2; exit 2";
        let no = path(&r, &format!("{name}-no"), helpers, Some(refuses))?;
        for posture in ["ask", "deny"] {
            let (status, told, said) = ran(&r, &command, &well, posture)?;
            assert_eq!(
                (status, told.as_str(), said.as_str()),
                (0, "{\"decided\":1}\n", "noted\n"),
                "{name} {posture}"
            );
            let (status, _, said) = ran(&r, &command, &no, posture)?;
            assert_eq!((status, said.as_str()), (2, "no\n"), "{name} {posture}");
        }
        let crash = path(&r, &format!("{name}-crash"), helpers, Some("exit 101"))?;
        answered(&ran(&r, &command, &crash, "deny")?.1, "deny")?;
    }
    Ok(())
}

/// The SessionStart registration says once that the binary is missing, as
/// a `systemMessage` (shown to the operator, never added to the model's
/// context), under every posture, and never blocks (#718).
#[test]
fn session_start_says_the_binary_is_missing_to_the_operator_and_never_blocks() -> Result {
    let r = root("missing")?;
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/writfold/hooks/hooks.json");
    let config: Value = serde_json::from_str(&fs::read_to_string(file)?)?;
    let command = config["hooks"]["SessionStart"][0]["hooks"][0]["command"]
        .as_str()
        .ok_or("command")?;
    let empty = r.0.join("empty-path").display().to_string();
    for posture in [None, Some("ask"), Some("deny")] {
        let mut env = vec![("PATH", empty.as_str())];
        if let Some(posture) = posture {
            env.push(("CLAUDE_PLUGIN_OPTION_POSTURE", posture));
        }
        let out = run(&r.0, "/bin/sh", &["-c", command], &env, "{}")?;
        assert_eq!(out.status.code(), Some(0), "{posture:?}");
        let value: Value = serde_json::from_slice(&out.stdout)?;
        let said = value["systemMessage"].as_str().ok_or("systemMessage")?;
        assert!(
            said.contains("not on PATH") && said.contains("install.sh"),
            "{said}"
        );
        assert!(
            value.get("hookSpecificOutput").is_none(),
            "nothing is added to the model's context"
        );
        assert!(out.stderr.is_empty());
    }
    Ok(())
}

#[test]
fn a_closed_posture_decides_at_the_deadline() -> Result {
    let r = root("deadline")?;
    let kb = r.0.join("kb").display().to_string();
    let args = ["kb", "hook", "pre-tool-use", "--posture", "deny"];
    // A limit of 0 ms alone does not make a hook late: a decision that is
    // already there is taken. So the work is held: the rule's line in the
    // guard log goes to a pipe nobody reads.
    let rules = r.0.join("kb/.writfold/guards");
    fs::create_dir_all(&rules)?;
    let rule = rules.join("shell.toml");
    fs::write(
        &rule,
        "schema = \"writfold-guard-rule/1\"\nid = \"shell\"\nevent = \"pre-tool-use\"\ntools = [\"Bash\"]\nrequire = [\"run.current\"]\naction = \"deny\"\ndescription = \"a shell only in a run\"\n",
    )?;
    let made = crate::own_home::command("git")
        .args(["init", "-q"])
        .arg(r.0.join("kb"))
        .status()?;
    assert!(made.success(), "git init");
    let log = r.0.join("kb/.git/writfold/guard-log.jsonl");
    fs::create_dir_all(r.0.join("kb/.git/writfold"))?;
    let made = crate::own_home::command("mkfifo").arg(&log).status()?;
    assert!(made.success(), "mkfifo");
    let late = run(
        &r.0,
        WRITFOLD,
        &args,
        &[("WRITFOLD_KB", &kb), ("WRITFOLD_HOOK_DEADLINE_MS", "200")],
        &event(&r),
    )?;
    fs::remove_file(&log)?;
    fs::remove_file(&rule)?;
    assert_eq!(late.status.code(), Some(0));
    let value: Value = serde_json::from_slice(&late.stdout)?;
    let specific = &value["hookSpecificOutput"];
    assert_eq!(specific["permissionDecision"], "deny", "{value}");
    let reason = specific["permissionDecisionReason"]
        .as_str()
        .ok_or("reason")?;
    assert!(reason.contains("the hook's time was over"), "{reason}");
    let said = String::from_utf8_lossy(&late.stderr);
    assert!(said.contains("did not decide within 200 ms"), "{said}");
    let in_time = run(&r.0, WRITFOLD, &args, &[("WRITFOLD_KB", &kb)], &event(&r))?;
    assert!(
        in_time.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&in_time.stdout)
    );
    let by_option = run(
        &r.0,
        WRITFOLD,
        &["kb", "hook", "pre-tool-use"],
        &[
            ("CLAUDE_PLUGIN_OPTION_POSTURE", "ask"),
            ("WRITFOLD_KB", "/nonexistent"),
        ],
        &event(&r),
    )?;
    let value: Value = serde_json::from_slice(&by_option.stdout)?;
    assert_eq!(
        value["hookSpecificOutput"]["permissionDecision"], "ask",
        "{value}"
    );
    Ok(())
}
