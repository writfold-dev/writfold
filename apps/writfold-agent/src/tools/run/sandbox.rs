//! The containment one command runs in (#456): bubblewrap, with every
//! namespace unshared. The root file system is read-only; the work tree is
//! writable only when the call was granted a write, and its `.git`,
//! `.writfold/` and the KB stay read-only even then. The home directory is
//! hidden, there is no network unless granted, and the command and all its
//! descendants live in their own process namespace, so stopping the
//! sandbox stops every one of them. This is containment, not proof: the
//! kernel and bubblewrap are trusted, not checked. A filter on system calls
//! ([`super::seccomp`], #649) denies the ones a build never needs.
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

/// An empty file to bind over a credential file, so it reads as empty.
fn empty_file() -> Option<std::path::PathBuf> {
    let path = std::env::temp_dir().join(format!("writfold-empty-{}", std::process::id()));
    std::fs::write(&path, b"").ok()?;
    Some(path)
}

/// Bind `path` read-only over itself, if it exists.
fn keep(cmd: &mut Command, path: &Path) {
    if path.exists() {
        cmd.arg("--ro-bind").arg(path).arg(path);
    }
}

/// Folders beyond the work tree that an approved call adds: the ones to
/// read and the ones to change, each resolved and existing.
#[derive(Default)]
pub struct Folders {
    pub read: Vec<std::path::PathBuf>,
    pub write: Vec<std::path::PathBuf>,
}

/// A folder as the call named it: `~/` is the home folder, anything else
/// is absolute with no `..`; it must exist. The home folder itself and
/// the whole file system are never a folder.
pub fn resolve(named: &str, home: Option<&Path>) -> Result<std::path::PathBuf, String> {
    let path = match named.strip_prefix("~/") {
        Some(rest) => home.ok_or("the home folder is unknown")?.join(rest),
        None => std::path::PathBuf::from(named),
    };
    if !path.is_absolute()
        || path
            .components()
            .any(|c| c == std::path::Component::ParentDir)
    {
        return Err(format!(
            "{named}: a folder is absolute (or `~/…`) with no `..`"
        ));
    }
    let real = std::fs::canonicalize(&path).map_err(|why| format!("{named}: {why}"))?;
    if real.parent().is_none() || home.is_some_and(|home| real == home) {
        return Err(format!(
            "{named}: the root and the home folder are not folders to bind"
        ));
    }
    Ok(real)
}

/// The sandbox with the system-call filter loaded (#649): bubblewrap reads
/// the program from a file descriptor, which a shell opens and leaves to
/// `exec`. With no filter for this machine the sandbox runs as it is.
fn filtered(cmd: Command) -> Command {
    let Some(file) = super::seccomp::file() else {
        return cmd;
    };
    let mut wrapped = Command::new("sh");
    wrapped
        .args(["-c", "exec bwrap --seccomp 9 \"$@\" 9<\"$0\""])
        .arg(file)
        .args(cmd.get_args());
    wrapped
}

/// `sh -c line` in the sandbox, in `tree`.
/// The command with no sandbox (an approved open run): `sh -c` in the work
/// tree, in a process group of its own so every descendant can be stopped.
pub fn open(tree: &Path, line: &str) -> Command {
    use std::os::unix::process::CommandExt;
    let mut cmd = Command::new("sh");
    cmd.arg("-c")
        .arg(line)
        .current_dir(tree)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

pub fn command(
    tree: &Path,
    kb: &Path,
    line: &str,
    (write, network): (bool, bool),
    (more, roots): (&Folders, &crate::roots::Roots),
) -> Command {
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
    for root in &roots.bind {
        cmd.arg("--ro-bind").arg(root).arg(root);
    }
    if let Some(empty) = (!roots.masked.is_empty()).then(empty_file).flatten() {
        for file in &roots.masked {
            cmd.arg("--ro-bind").arg(&empty).arg(file);
        }
    }
    cmd.arg(if write { "--bind" } else { "--ro-bind" })
        .arg(tree)
        .arg(tree);
    for (folders, flag) in [(&more.read, "--ro-bind"), (&more.write, "--bind")] {
        for folder in folders {
            cmd.arg(flag).arg(folder).arg(folder);
        }
    }
    keep(&mut cmd, &tree.join(".git"));
    keep(&mut cmd, &tree.join(".writfold"));
    if kb != tree {
        keep(&mut cmd, kb);
    }
    cmd.arg("--chdir").arg(tree);
    let mut path: Vec<String> = roots.path.iter().map(|p| p.display().to_string()).collect();
    path.push("/usr/local/bin:/usr/bin:/bin".into());
    cmd.args(["--clearenv", "--setenv", "PATH", &path.join(":")]);
    for (name, value) in &roots.env {
        cmd.args(["--setenv", name, value]);
    }
    cmd.args(["--setenv", "LANG", "C.UTF-8", "--setenv", "HOME", "/tmp"]);
    cmd.args(["/bin/sh", "-c", line]);
    let mut cmd = filtered(cmd);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}
