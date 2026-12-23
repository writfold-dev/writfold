//! `sites.whole` from Git's hooks (#745): `writfold kb guard check` reads
//! the word for the session named by `--session` or `$WRITFOLD_SESSION`;
//! with none it asks whether an agent host's shell marker is in its
//! environment. A commit from a shell with the marker and no session is
//! refused; with no marker the word is met, with a line saying so, and the
//! other requirements still hold; a session with a hole is refused.
mod own_home;
use std::path::Path;
use std::process::Output;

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

fn commit(dir: &Path, extra: &[&str], env: &[(&str, &str)]) -> Result<Output> {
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
    Ok(cmd.output()?)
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
