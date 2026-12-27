//! The command line and the hook follow one order for "which KB" (#1676):
//! the same folders and environments, asked of both.
mod own_home;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

type Result<T = (), E = Box<dyn std::error::Error>> = std::result::Result<T, E>;

fn writfold(top: &Path, cwd: &str, variable: &str) -> Command {
    let mut command = own_home::command(env!("CARGO_BIN_EXE_writfold"));
    command
        .current_dir(top.join(cwd))
        .env("HOME", top.join("home"))
        .env_remove("WRITFOLD_KB")
        .env_remove("WRITFOLD_SESSION");
    if !variable.is_empty() {
        command.env("WRITFOLD_KB", top.join(variable));
    }
    command
}

fn said(command: &mut Command, input: &str) -> Result<String> {
    let mut child = (command.stdin(Stdio::piped()).stdout(Stdio::piped()))
        .stderr(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or("no stdin")?
        .write_all(input.as_bytes())?;
    let out = child.wait_with_output()?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
}

/// KBs `var`, `set`, `above` and `home/kb`, each with one run named after
/// it, and a repository inside `above` whose setting names `set`.
fn laid(name: &str) -> Result<PathBuf> {
    let top =
        std::env::temp_dir().join(format!("writfold-which-cli-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&top);
    for dir in [
        "above/proj/.git",
        "above/proj/.writfold",
        "above/plain",
        "bare",
    ] {
        fs::create_dir_all(top.join(dir))?;
    }
    fs::write(
        top.join("above/proj/.writfold/kb.toml"),
        "kb = \"../../set\"\n",
    )?;
    let top = fs::canonicalize(top)?;
    for (kb, task) in [
        ("var", "in-var"),
        ("set", "in-set"),
        ("above", "in-above"),
        ("home/kb", "in-home"),
    ] {
        fs::create_dir_all(top.join(kb).join("inventory/assets"))?;
        let git = own_home::command("git")
            .current_dir(top.join(kb))
            .args(["init", "-q"])
            .status()?;
        assert!(git.success());
        let made = said(
            writfold(&top, "bare", "")
                .args(["kb", "checkpoint", "--kb"])
                .arg(top.join(kb))
                .args(["--new-run", "--project", "p", "--task", task, "--note", "n"]),
            "",
        )?;
        assert!(!made.contains("writfold kb:"), "{made}");
    }
    Ok(top)
}

#[test]
fn the_command_line_and_the_hook_say_the_same_kb() -> Result {
    let top = laid("both")?;
    for (cwd, variable, task) in [
        ("above/proj", "var", "in-var"),
        ("above/proj", "", "in-set"),
        ("above/plain", "", "in-above"),
        ("bare", "var", "in-var"),
    ] {
        let listed = said(
            writfold(&top, cwd, variable).args(["kb", "runs", "--open"]),
            "",
        )?;
        let event = format!(
            "{{\"session_id\":\"s1\",\"cwd\":\"{}\",\"source\":\"startup\"}}",
            top.join(cwd).display()
        );
        let briefed = said(
            writfold(&top, cwd, variable).args(["kb", "hook", "session-start"]),
            &event,
        )?;
        for (entry, text) in [("runs", &listed), ("hook", &briefed)] {
            assert!(
                text.contains(task),
                "{entry} in {cwd} with {variable:?}: {text}"
            );
        }
    }
    fs::remove_dir_all(top)?;
    Ok(())
}

#[test]
fn a_person_is_answered_from_the_home_kb_and_told_so_and_a_hook_is_not() -> Result {
    let top = laid("home")?;
    let mut command = writfold(&top, "bare", "");
    let out = command.args(["kb", "runs", "--open", "--json"]).output()?;
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(
        stdout.contains("in-home") && !stdout.contains("using ~/kb"),
        "{stdout}"
    );
    assert!(stderr.contains("using ~/kb"), "{stderr}");
    let named = said(
        writfold(&top, "above/plain", "").args(["kb", "runs", "--open"]),
        "",
    )?;
    assert!(!named.contains("using ~/kb"), "{named}");
    let event = format!(
        "{{\"session_id\":\"s1\",\"cwd\":\"{}\",\"source\":\"startup\"}}",
        top.join("bare").display()
    );
    let briefed = said(
        writfold(&top, "bare", "").args(["kb", "hook", "session-start"]),
        &event,
    )?;
    assert!(!briefed.contains("in-home"), "{briefed}");
    fs::remove_dir_all(top)?;
    Ok(())
}
