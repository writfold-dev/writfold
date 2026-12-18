//! The containment one command runs in (#456): bubblewrap, with every
//! namespace unshared. The root file system is read-only; the work tree is
//! writable only when the call was granted a write, and its `.git`,
//! `.writfold/` and the KB stay read-only even then. The home directory is
//! hidden, there is no network unless granted, and the command and all its
//! descendants live in their own process namespace, so stopping the
//! sandbox stops every one of them. This is containment, not proof: the
//! kernel and bubblewrap are trusted, not checked.
use std::path::Path;
use std::process::{Command, Stdio};

/// Whether containment works on this machine: one empty sandbox, run.
pub fn available() -> bool {
    Command::new("bwrap")
        .args(["--die-with-parent", "--unshare-all", "--ro-bind", "/", "/"])
        .args(["--dev", "/dev", "--proc", "/proc", "/bin/true"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Bind `path` read-only over itself, if it exists.
fn keep(cmd: &mut Command, path: &Path) {
    if path.exists() {
        cmd.arg("--ro-bind").arg(path).arg(path);
    }
}

/// `sh -c line` in the sandbox, in `tree`.
pub fn command(tree: &Path, kb: &Path, line: &str, write: bool, network: bool) -> Command {
    let mut cmd = Command::new("bwrap");
    cmd.args(["--die-with-parent", "--new-session", "--unshare-all"]);
    if network {
        cmd.arg("--share-net");
    }
    cmd.args([
        "--ro-bind",
        "/",
        "/",
        "--dev",
        "/dev",
        "--proc",
        "/proc",
        "--tmpfs",
        "/tmp",
    ]);
    // The home directory is hidden even when the work tree is inside it:
    // the tree is bound back over the empty one.
    if let Some(home) = std::env::var_os("HOME") {
        cmd.arg("--tmpfs").arg(home);
    }
    cmd.arg(if write { "--bind" } else { "--ro-bind" })
        .arg(tree)
        .arg(tree);
    keep(&mut cmd, &tree.join(".git"));
    keep(&mut cmd, &tree.join(".writfold"));
    if kb != tree {
        keep(&mut cmd, kb);
    }
    cmd.arg("--chdir").arg(tree);
    cmd.args([
        "--clearenv",
        "--setenv",
        "PATH",
        "/usr/local/bin:/usr/bin:/bin",
    ]);
    cmd.args(["--setenv", "LANG", "C.UTF-8", "--setenv", "HOME", "/tmp"]);
    cmd.args(["/bin/sh", "-c", line]);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}
