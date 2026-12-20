//! The containment one `run` command runs in (#456): the shared sandbox in
//! [`writfold_runtime::contain`] (bubblewrap, every namespace unshared, a
//! read-only root, the work tree writable only for a granted write, `.git`,
//! `.writfold/` and the KB read-only, no network unless granted, a system-call
//! filter), with this tool's own way to run a command open.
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

    /// The argv to give the sandbox. A word with no `/` is looked for in
    /// the tool roots and the standard directories, the sandbox's own
    /// `PATH`: bubblewrap would look in its caller's.
    fn argv(self, roots: &crate::roots::Roots) -> Vec<String> {
        match self {
            Program::Shell(line) => vec!["/bin/sh".to_owned(), "-c".to_owned(), line.to_owned()],
            Program::Argv(words) => {
                let mut out = words.to_vec();
                if let Some(first) = words.first().filter(|first| !first.contains('/')) {
                    let tools = roots.tools();
                    let dirs = (tools.path.iter().map(|dir| dir.display().to_string()))
                        .chain(["/usr/local/bin", "/usr/bin", "/bin"].map(str::to_owned));
                    let found = dirs
                        .map(|dir| Path::new(&dir).join(first))
                        .find(|file| is_program(file));
                    if let (Some(file), Some(slot)) = (found, out.first_mut()) {
                        *slot = file.display().to_string();
                    }
                }
                out
            }
        }
    }
}

/// Whether `file` is a program: a file with an execute bit.
fn is_program(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(file)
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

/// The command with no sandbox (an approved open run), in the work tree, in
/// a process group of its own so every descendant can be stopped.
pub fn open(tree: &Path, program: Program<'_>, session: &str) -> Command {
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
    let env = [("WRITFOLD_SESSION".to_owned(), session.to_owned())];
    writfold_runtime::contain::command(&Spec {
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
