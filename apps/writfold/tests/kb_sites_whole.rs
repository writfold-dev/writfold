//! `sites.whole` from Git's hooks (#745): `writfold kb guard check` reads
//! the word for the session named by `--session` or `$WRITFOLD_SESSION`;
//! with none it asks whether an agent host's shell marker is in its
//! environment. A commit from a shell with the marker and no session is
//! refused; with no marker the word is met, with a line saying so, and the
//! other requirements still hold; a session with a hole is refused.
mod own_home;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

#[path = "scratch/mod.rs"]
mod scratch;
use scratch::Dir;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

const WHOLE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"whole-session-delivers\"\nevent = \"pre-tool-use\"\ncommands = [\"git commit\", \"git push\"]\nrequire = [\"sites.whole\"]\naction = \"deny\"\n";
const BOTH: &str = "schema = \"writfold-guard-rule/1\"\nid = \"whole-and-run\"\nevent = \"pre-tool-use\"\ncommands = [\"git commit\"]\nrequire = [\"sites.whole\", \"run.current\"]\naction = \"deny\"\n";

fn kb(dir: &Path, rule: &str) -> Result {
    let id = rule
        .lines()
        .nth(1)
        .and_then(|l| l.split('"').nth(1))
        .ok_or("id")?;
    let git = |args: &[&str]| {
        crate::own_home::command("git")
            .args(args)
            .current_dir(dir)
            .output()
    };
    std::fs::create_dir_all(dir)?;
    git(&["init", "-q", "-b", "main"])?;
    let init = crate::own_home::command(env!("CARGO_BIN_EXE_writfold"))
        .args(["kb", "init", "--example", "vocabulary"])
        .current_dir(dir)
        .output()?;
    assert!(init.status.success(), "{init:?}");
    std::fs::create_dir_all(dir.join(".writfold/guards"))?;
    std::fs::write(dir.join(format!(".writfold/guards/{id}.toml")), rule)?;
    Ok(())
}

fn command(dir: &Path, extra: &[&str], env: &[(&str, &str)]) -> Command {
    let mut cmd = crate::own_home::command(env!("CARGO_BIN_EXE_writfold"));
    cmd.args([
        "kb",
        "guard",
        "check",
        "--kind",
        "shell",
        "--command",
        "git commit",
    ])
    .args(extra)
    .current_dir(dir)
    .env_remove("WRITFOLD_KB")
    .env_remove("WRITFOLD_SESSION")
    .env_remove("CLAUDECODE");
    for (k, v) in env {
        cmd.env(k, v);
    }
    cmd
}

fn commit(dir: &Path, extra: &[&str], env: &[(&str, &str)]) -> Result<Output> {
    Ok(command(dir, extra, env).output()?)
}

fn said(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

#[test]
fn a_shell_with_the_marker_and_no_session_is_refused() -> Result {
    let scratch = Dir::new("whole-marker")?;
    let dir = scratch.join("kb");
    kb(&dir, WHOLE)?;
    let out = commit(&dir, &[], &[("CLAUDECODE", "1")])?;
    let text = said(&out);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("owes: no session"), "{text}");
    assert!(text.contains("next: writfold kb guard selftest"), "{text}");
    Ok(())
}

#[test]
fn no_marker_and_no_session_is_not_asked_and_says_so() -> Result {
    let scratch = Dir::new("whole-plain")?;
    let dir = scratch.join("kb");
    kb(&dir, WHOLE)?;
    let out = commit(&dir, &[], &[])?;
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    assert!(
        text.contains(
            "sites.whole: no agent session here (no WRITFOLD_SESSION, no host marker); not asked"
        ),
        "{text}"
    );
    Ok(())
}

#[test]
fn no_marker_still_leaves_the_other_requirements() -> Result {
    let scratch = Dir::new("whole-held")?;
    let dir = scratch.join("kb");
    kb(&dir, BOTH)?;
    let out = commit(&dir, &[], &[])?;
    let text = said(&out);
    assert!(!out.status.success(), "{text}");
    assert!(
        text.contains("run.current") || text.contains("no current KB run"),
        "{text}"
    );
    Ok(())
}

#[test]
fn a_session_with_a_hole_is_refused_and_a_whole_one_is_not() -> Result {
    let scratch = Dir::new("whole-session")?;
    let dir = scratch.join("kb");
    kb(&dir, WHOLE)?;
    let seen = dir.join(".git/writfold/seen");
    std::fs::create_dir_all(&seen)?;
    std::fs::write(seen.join("hole1.seen"), "site session-start\npost Bash\n")?;
    std::fs::write(
        seen.join("whole1.seen"),
        "site session-start\npre Bash pass\npost Bash\n",
    )?;
    let hole = commit(&dir, &["--session", "hole1"], &[])?;
    let text = said(&hole);
    assert!(!hole.status.success(), "{text}");
    assert!(
        text.contains("not whole") && text.contains("pre Bash"),
        "{text}"
    );
    let whole = commit(&dir, &["--session", "whole1"], &[])?;
    assert!(whole.status.success(), "{}", said(&whole));
    // The environment names the session as `--session` does.
    let by_env = commit(&dir, &[], &[("WRITFOLD_SESSION", "hole1")])?;
    assert!(!by_env.status.success(), "{}", said(&by_env));
    Ok(())
}

/// Runs the commit's check and ends it when it has not answered: a binding
/// that is a pipe must hold up nothing.
fn bounded(dir: &Path) -> Result<Output> {
    let mut cmd = command(dir, &[], &[]);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn()?;
    for _ in 0..600 {
        if child.try_wait()?.is_some() {
            return Ok(child.wait_with_output()?);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    child.kill()?;
    child.wait()?;
    Err("the check did not end".into())
}

#[test]
fn a_binding_that_does_not_read_makes_the_shell_an_agents() -> Result {
    for case in [
        "pipe",
        "no permission",
        "not UTF-8",
        "folder",
        "does not parse",
        "link to nothing",
        "folder link to nothing",
        "absent",
    ] {
        let scratch = Dir::new("whole-binding")?;
        let dir = scratch.join("kb");
        kb(&dir, WHOLE)?;
        let at = dir.join(".writfold/harness/host.toml");
        let bindings = dir.join(".writfold/harness");
        if case != "folder link to nothing" {
            std::fs::create_dir_all(&bindings)?;
        }
        match case {
            "pipe" => {
                let made = crate::own_home::command("mkfifo").arg(&at).status()?;
                assert!(made.success(), "mkfifo");
            }
            "no permission" => {
                std::fs::write(&at, "held")?;
                std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o000))?;
                // Root reads what no permission is given for.
                if std::fs::read(&at).is_ok() {
                    continue;
                }
            }
            "not UTF-8" => std::fs::write(&at, [0xff, 0xfe])?,
            "folder" => std::fs::create_dir(&at)?,
            "does not parse" => std::fs::write(&at, "shell_marker = 7\n")?,
            "link to nothing" => std::os::unix::fs::symlink("gone", &at)?,
            "folder link to nothing" => std::os::unix::fs::symlink("gone", &bindings)?,
            _ => {}
        }
        let out = bounded(&dir)?;
        let text = said(&out);
        if case == "absent" {
            assert!(out.status.success(), "{text}");
            assert!(text.contains("not asked"), "{text}");
            continue;
        }
        assert!(!out.status.success(), "{case}: {text}");
        assert!(text.contains("owes: no session"), "{case}: {text}");
        let file = match case {
            "folder link to nothing" => ".writfold/harness",
            _ => ".writfold/harness/host.toml",
        };
        let note = format!("this shell is taken for an agent's, because {file} cannot be read");
        // Once as a note, once in what the refusal owes.
        assert_eq!(text.matches(&note).count(), 2, "{case}: {text}");
        assert!(!text.contains("an agent host's shell"), "{case}: {text}");
    }
    Ok(())
}
