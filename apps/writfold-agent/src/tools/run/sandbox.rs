//! The containment one `run` command runs in (#456): the shared sandbox in
//! [`writfold_runtime::contain`] (bubblewrap, every namespace unshared, a
//! read-only root, the work tree writable only for a granted write, `.git`,
//! `.writfold/` and the KB read-only, no network unless granted, a system-call
//! filter), with this tool's own way to run a command open.
use std::path::{Path, PathBuf};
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

/// The folders on the sandbox's own `PATH`, in order.
pub fn dirs(roots: &crate::roots::Roots) -> Vec<PathBuf> {
    let standard = ["/usr/local/bin", "/usr/bin", "/bin"].map(PathBuf::from);
    roots.tools().path.into_iter().chain(standard).collect()
}

/// The first program called `name` in `dirs`.
pub fn find(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    (dirs.iter().map(|dir| dir.join(name))).find(|file| is_program(file))
}

/// Whether `file` is a program: a file with an execute bit.
fn is_program(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(file)
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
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
