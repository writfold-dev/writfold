//! The containment one `run` command runs in (#456): the shared sandbox in
//! [`writfold_runtime::contain`] (bubblewrap, every namespace unshared, a
//! read-only root, the work tree writable only for a granted write, `.git`,
//! `.writfold/` and the KB read-only, no network unless granted, a system-call
//! filter), with this tool's own way to run a command open.
pub use crate::roots::programs::{dirs, find};
use std::path::Path;
use std::process::{Command, Stdio};
use writfold_runtime::contain::Spec;
pub use writfold_runtime::contain::{Folders, available, resolve};

/// What runs: one plain argv, executed without a shell, or a line the shell
/// reads (#547).
#[derive(Clone, Copy, Debug)]
pub enum Program<'a> {
    Argv(&'a [String]),
    Shell(&'a str),
}

impl<'a> Program<'a> {
    /// The words when the line is one plain argv, else the line.
    pub fn of(line: &'a str, words: Option<&'a [String]>) -> Self {
        words.map_or(Program::Shell(line), Program::Argv)
    }

    /// The program's name, when it has no `/` and the sandbox's path does
    /// not have it: it cannot start (#907).
    pub fn missing(self, roots: &crate::roots::Roots) -> Option<&'a str> {
        let Program::Argv(words) = self else {
            return None;
        };
        let name = words.first().filter(|name| !name.contains('/'))?;
        find(name, &dirs(roots)).is_none().then_some(name)
    }

    /// The argv to give the sandbox. A word with no `/` is looked for in
    /// the tool roots and the standard directories, the sandbox's own
    /// `PATH`: bubblewrap would look in its caller's.
    fn argv(self, roots: &crate::roots::Roots) -> Vec<String> {
        match self {
            Program::Shell(line) => vec!["/bin/sh".to_owned(), "-c".to_owned(), line.to_owned()],
            Program::Argv(words) => {
                let mut out = words.to_vec();
                if let Some(slot) = out.first_mut().filter(|first| !first.contains('/'))
                    && let Some(file) = find(slot, &dirs(roots))
                {
                    *slot = file.display().to_string();
                }
                out
            }
        }
    }
}

/// The session's KB as a command is told it: the path does not depend on
/// where the command goes.
fn absolute(kb: &Path) -> String {
    let real = std::fs::canonicalize(kb).unwrap_or_else(|_| kb.to_owned());
    real.display().to_string()
}

/// The command with no sandbox (an approved open run), in the work tree, in
/// a process group of its own so every descendant can be stopped.
pub fn open(tree: &Path, kb: &Path, program: Program<'_>, session: &str) -> Command {
    use std::os::unix::process::CommandExt;
    let mut cmd = match program {
        Program::Argv(words) => {
            let mut cmd = Command::new(words.first().map_or("", String::as_str));
            cmd.args(words.iter().skip(1));
            cmd
        }
        Program::Shell(line) => {
            let mut cmd = Command::new("sh");
            cmd.arg("-c").arg(line);
            cmd
        }
    };
    cmd.env("WRITFOLD_SESSION", session)
        .env("WRITFOLD_KB", absolute(kb))
        .current_dir(tree)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

/// A background task in the sandbox (#989): the work tree is ALWAYS read-only,
/// and only the listed ignored folders (`outputs`, at most 16) are writable.
pub fn command_task(
    tree: &Path,
    kb: &Path,
    program: Program<'_>,
    network: bool,
    (more, roots, outputs): (&Folders, &crate::roots::Roots, &[std::path::PathBuf]),
    session: &str,
) -> Command {
    let argv = program.argv(roots);
    let env = [
        ("WRITFOLD_SESSION".to_owned(), session.to_owned()),
        ("WRITFOLD_KB".to_owned(), absolute(kb)),
    ];
    writfold_runtime::git::host::sandboxed(&Spec {
        tree,
        kb,
        write: false,
        network,
        more,
        outputs,
        tools: &roots.tools(),
        cwd: tree,
        env: &env,
        argv: &argv,
    })
}

/// The program in the sandbox, in `tree`.
pub fn command(
    tree: &Path,
    kb: &Path,
    program: Program<'_>,
    (write, network): (bool, bool),
    (more, roots): (&Folders, &crate::roots::Roots),
    session: &str,
) -> Command {
    let argv = program.argv(roots);
    let env = [
        ("WRITFOLD_SESSION".to_owned(), session.to_owned()),
        ("WRITFOLD_KB".to_owned(), absolute(kb)),
    ];
    writfold_runtime::git::host::sandboxed(&Spec {
        tree,
        kb,
        write,
        network,
        more,
        outputs: &[],
        tools: &roots.tools(),
        cwd: tree,
        env: &env,
        argv: &argv,
    })
}
