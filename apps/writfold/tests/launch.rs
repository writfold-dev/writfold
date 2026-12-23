//! Plain `writfold` starts `writfold-agent` found next to it or on PATH;
//! without one it says how to install it. Every subcommand is unchanged.
#![cfg(unix)]
mod own_home;
mod scratch;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Held for a whole test: one test writing an executable while another
/// forks lets the child inherit the open file, and the exec fails with
/// ETXTBSY ("Text file busy"). These four tests take turns.
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn turn() -> std::sync::MutexGuard<'static, ()> {
    TURN.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A folder under the build's own temp directory, not `/tmp`: a hard link
/// needs the binary's file system, and `/tmp` may be memory.
fn folder(name: &str) -> std::io::Result<scratch::Dir> {
    scratch::Dir::under(Path::new(env!("CARGO_TARGET_TMPDIR")), name)
}

/// The binary under a second name in `dir`. A copy was 178 MB a test; a
/// symbolic link would not do, because the program looks for the agent
/// beside the file the link points to.
fn link_of_binary(dir: &Path) -> std::io::Result<PathBuf> {
    let to = dir.join("writfold");
    std::fs::hard_link(env!("CARGO_BIN_EXE_writfold"), &to)?;
    Ok(to)
}

fn fake_agent(at: &std::path::Path) -> TestResult {
    std::fs::write(
        at,
        "#!/bin/sh\necho \"agent started with $# args, HERE=$HERE\"\n",
    )?;
    std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o755))?;
    Ok(())
}

#[test]
fn plain_writfold_starts_the_agent_beside_it() -> TestResult {
    let _turn = turn();
    let dir = folder("beside")?;
    let bin = link_of_binary(&dir)?;
    fake_agent(&dir.join("writfold-agent"))?;
    let out = crate::own_home::command(bin)
        .env("PATH", "")
        .env("HERE", "yes")
        .output()?;
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "agent started with 0 args, HERE=yes\n"
    );
    Ok(())
}

#[test]
fn plain_writfold_finds_the_agent_on_path() -> TestResult {
    let _turn = turn();
    let (dir, bin_dir) = (folder("path")?, scratch::Dir::new("pathbin")?);
    let bin = link_of_binary(&dir)?;
    fake_agent(&bin_dir.join("writfold-agent"))?;
    let out = crate::own_home::command(bin)
        .env("PATH", &*bin_dir)
        .env("HERE", "x")
        .output()?;
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("agent started"));
    Ok(())
}

#[test]
fn without_the_agent_it_shows_help_and_how_to_install() -> TestResult {
    let _turn = turn();
    let dir = folder("none")?;
    let bin = link_of_binary(&dir)?;
    let out = crate::own_home::command(bin).env("PATH", "").output()?;
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(said.contains("Usage"), "{said}");
    assert!(said.contains("install.sh | sh -s -- --agent"), "{said}");
    Ok(())
}

#[test]
fn subcommands_do_not_launch_the_agent() -> TestResult {
    let _turn = turn();
    let dir = folder("sub")?;
    let bin = link_of_binary(&dir)?;
    fake_agent(&dir.join("writfold-agent"))?;
    let out = crate::own_home::command(bin).arg("--version").output()?;
    assert!(!String::from_utf8_lossy(&out.stdout).contains("agent started"));
    assert!(out.status.success());
    Ok(())
}
