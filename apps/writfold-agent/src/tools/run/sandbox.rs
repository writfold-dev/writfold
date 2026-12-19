//! The containment one `run` command runs in (#456): the shared sandbox in
//! [`writfold_runtime::contain`] (bubblewrap, every namespace unshared, a
//! read-only root, the work tree writable only for a granted write, `.git`,
//! `.writfold/` and the KB read-only, no network unless granted, a system-call
//! filter), with this tool's own way to run a command open.
use std::path::Path;
use std::process::{Command, Stdio};
use writfold_runtime::contain::Spec;
pub use writfold_runtime::contain::{Folders, available, resolve};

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

/// `sh -c line` in the sandbox, in `tree`.
pub fn command(
    tree: &Path,
    kb: &Path,
    line: &str,
    (write, network): (bool, bool),
    (more, roots): (&Folders, &crate::roots::Roots),
) -> Command {
    let argv = ["/bin/sh".to_owned(), "-c".to_owned(), line.to_owned()];
    writfold_runtime::contain::command(&Spec {
        tree,
        kb,
        write,
        network,
        more,
        outputs: &[],
        tools: &roots.tools(),
        cwd: tree,
        env: &[],
        argv: &argv,
    })
}
