//! The sandbox one command runs in (#456): bubblewrap, with every
//! namespace unshared. The root file system is read-only; the work tree is
//! writable only when the call was granted a write, and its `.git`,
//! `.writfold/` and the KB stay read-only even then, as do the Git
//! directories a linked worktree keeps elsewhere. The home directory is
//! hidden, there is no network unless granted, and the command and all its
//! descendants live in their own process namespace, so stopping the
//! sandbox stops every one of them. A read-only file system does not stop a
//! connection to a socket on it, so the places services listen are hidden
//! and any other listening socket is covered ([`super::sockets`]). This is containment, not proof: the
//! kernel and bubblewrap are trusted, not checked. A filter on system calls
//! ([`super::seccomp`], #649) denies the ones a build never needs.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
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

/// Folders beyond the work tree that an approved call adds: the ones to
/// read and the ones to change, each resolved and existing.
#[derive(Default)]
pub struct Folders {
    pub read: Vec<std::path::PathBuf>,
    pub write: Vec<std::path::PathBuf>,
}

/// Whether `path` is the home folder, a folder that holds it or the file
/// system's root: what a sandbox never shows, so never a work tree, a tool
/// root or an approved folder (#936). Links are followed on both sides.
pub fn holds_home(path: &Path, home: Option<&Path>) -> bool {
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let path = real(path);
    path.parent().is_none() || home.is_some_and(|home| real(home).starts_with(&path))
}

/// A folder as the call named it: `~/` is the home folder, anything else
/// is absolute with no `..`; it must exist. The home folder, a folder that
/// holds it and the whole file system are never a folder.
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
    if holds_home(&real, home) {
        return Err(format!(
            "{named}: the root, the home folder and a folder that holds it are not folders to bind"
        ));
    }
    Ok(real)
}

/// The sandbox with the system-call filter loaded (#649): bubblewrap reads
/// the program from file descriptor 9. The shell writes the filter's bytes
/// (`printf`, in octal escapes) into a pipe, which it hands to bubblewrap as
/// 9, with the null device as the command's own input. No file holds the
/// filter. With no filter for this machine the sandbox runs as it is.
fn filtered(cmd: Command) -> Command {
    let Some(format) = super::seccomp::printf_format() else {
        return cmd;
    };
    let script =
        format!("printf '{format}' | {{ exec bwrap --seccomp 9 \"$@\" 9<&0 </dev/null; }}");
    let mut wrapped = Command::new("sh");
    wrapped.args(["-c", &script, "sh"]).args(cmd.get_args());
    wrapped
}

/// The tool roots a sandbox binds: the session's, as it resolved them.
#[derive(Clone, Debug, Default)]
pub struct Tools {
    /// Bound read-only at their own path.
    pub bind: Vec<PathBuf>,
    /// Credential files inside them, bound over by an empty file.
    pub masked: Vec<PathBuf>,
    /// Roots that are or hold a `bin`, in the order declared.
    pub path: Vec<PathBuf>,
    /// Variables that pass through, with the values this process has.
    pub env: Vec<(String, String)>,
    /// Folder links made again inside: where each stands, and where it leads.
    pub links: Vec<(PathBuf, PathBuf)>,
}

/// One sandbox: the work tree and the KB, what is writable, and the
/// program to run in it.
pub struct Spec<'a> {
    pub tree: &'a Path,
    pub kb: &'a Path,
    /// The whole work tree is writable (its `.git`, `.writfold/` and the
    /// KB stay read-only).
    pub write: bool,
    pub network: bool,
    /// Approved folders beyond the tree.
    pub more: &'a Folders,
    /// Writable places bound last, so they stay writable inside a read-only
    /// `.writfold/` or KB: a gate's declared outputs and its artifacts.
    pub outputs: &'a [PathBuf],
    pub tools: &'a Tools,
    /// The working directory.
    pub cwd: &'a Path,
    /// Variables the command gets besides `PATH`, `LANG` and `HOME`.
    pub env: &'a [(String, String)],
    /// The program and its arguments.
    pub argv: &'a [String],
}

/// Every place the sandbox shows again inside a hidden one.
fn bound(spec: &Spec<'_>) -> Vec<PathBuf> {
    let mut all = vec![spec.tree.to_owned(), spec.kb.to_owned()];
    all.extend(super::gitdir::outside(spec.tree));
    for more in [&spec.tools.bind, &spec.more.read, &spec.more.write] {
        all.extend(more.iter().cloned());
    }
    all.extend(spec.outputs.iter().cloned());
    all
}

/// The folder links that can be made, one for each path. One that cannot
/// would fail the whole command, so it is left out: a link a bind goes
/// through or holds is there already, and one outside an emptied place is
/// the file system's own.
fn links(spec: &Spec<'_>, hidden: &[PathBuf]) -> BTreeMap<PathBuf, PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut empty = hidden.to_vec();
    empty.push(PathBuf::from("/tmp"));
    empty.extend(home.map(|home| std::fs::canonicalize(&home).unwrap_or(home)));
    let bound = bound(spec);
    let free = |link: &PathBuf| {
        empty
            .iter()
            .any(|place| link != place && link.starts_with(place))
            && !(bound.iter()).any(|at| at.starts_with(link) || link.starts_with(at))
    };
    let mut made = BTreeMap::<PathBuf, PathBuf>::new();
    // Sorted, a link below another follows it: that one is not made.
    let mut asked: Vec<_> = spec.tools.links.iter().filter(|(at, _)| free(at)).collect();
    asked.sort();
    for (link, leads) in asked {
        if !made.keys().any(|above| link.starts_with(above)) {
            made.insert(link.clone(), leads.clone());
        }
    }
    made
}

pub fn command(spec: &Spec<'_>) -> Command {
    let (tree, kb, tools) = (spec.tree, spec.kb, spec.tools);
    let mut cmd = Command::new("bwrap");
    cmd.args(["--die-with-parent", "--new-session", "--unshare-all"]);
    if spec.network {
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
    // Before every bind below, so a tree or a tool under one of them is
    // bound back over the empty folder.
    let hidden = super::sockets::hidden();
    for place in &hidden {
        cmd.arg("--tmpfs").arg(place);
    }
    if spec.network
        && let Some(file) = super::sockets::resolver(&hidden)
    {
        keep(&mut cmd, &file);
    }
    // The home directory is hidden even when the work tree is inside it:
    // the tree is bound back over the empty one.
    if let Some(home) = std::env::var_os("HOME") {
        cmd.arg("--tmpfs").arg(home);
    }
    for root in &tools.bind {
        cmd.arg("--ro-bind").arg(root).arg(root);
    }
    for (link, leads) in links(spec, &hidden) {
        cmd.arg("--symlink").arg(leads).arg(link);
    }
    // A credential file is bound over by the null device: it reads as empty.
    for file in &tools.masked {
        cmd.arg("--ro-bind").arg("/dev/null").arg(file);
    }
    cmd.arg(if spec.write { "--bind" } else { "--ro-bind" })
        .arg(tree)
        .arg(tree);
    for (folders, flag) in [(&spec.more.read, "--ro-bind"), (&spec.more.write, "--bind")] {
        // A tool root is bound already, with its credential files covered:
        // a second bind to read would uncover them.
        let again = |folder: &&PathBuf| flag == "--ro-bind" && tools.bind.contains(folder);
        for folder in folders.iter().filter(|folder| !again(folder)) {
            cmd.arg(flag).arg(folder).arg(folder);
        }
    }
    keep(&mut cmd, &tree.join(".git"));
    // A linked worktree's Git state is under another checkout (#845).
    for dir in super::gitdir::outside(tree) {
        keep(&mut cmd, &dir);
    }
    keep(&mut cmd, &tree.join(".writfold"));
    if kb != tree {
        keep(&mut cmd, kb);
    }
    for place in spec.outputs {
        cmd.arg("--bind").arg(place).arg(place);
    }
    // After every bind, so a socket in a folder bound back is covered too.
    for socket in super::sockets::listening(&hidden, &bound(spec)) {
        cmd.arg("--ro-bind").arg("/dev/null").arg(socket);
    }
    cmd.arg("--chdir").arg(spec.cwd);
    let mut path: Vec<String> = tools.path.iter().map(|p| p.display().to_string()).collect();
    path.push("/usr/local/bin:/usr/bin:/bin".into());
    cmd.args(["--clearenv", "--setenv", "PATH", &path.join(":")]);
    for (name, value) in tools.env.iter().chain(spec.env) {
        cmd.args(["--setenv", name, value]);
    }
    cmd.args(["--setenv", "LANG", "C.UTF-8", "--setenv", "HOME", "/tmp"]);
    cmd.args(spec.argv);
    let mut cmd = filtered(cmd);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

#[cfg(test)]
mod tests {
    use super::{Folders, Spec, Tools, command};
    use std::path::{Path, PathBuf};

    /// A folder that is a tool root and a call's folder to read is bound
    /// once, so the cover over its credential files stays (#956, #981).
    #[test]
    fn a_tool_root_is_not_bound_again_to_be_read() {
        let (tree, folder) = (Path::new("/w/tree"), PathBuf::from("/h/tool"));
        let more = Folders {
            read: vec![folder.clone(), "/h/other".into()],
            write: Vec::new(),
        };
        let tools = Tools {
            bind: vec![folder.clone()],
            ..Tools::default()
        };
        let made = command(&Spec {
            tree,
            kb: tree,
            write: false,
            network: false,
            more: &more,
            outputs: &[],
            tools: &tools,
            cwd: tree,
            env: &[],
            argv: &["true".to_owned()],
        });
        let args: Vec<_> = made.get_args().collect();
        let binds = |of: &str| {
            let three = |a: &&[&std::ffi::OsStr]| a[0] == "--ro-bind" && a[1] == of && a[2] == of;
            args.windows(3).filter(three).count()
        };
        assert_eq!(binds("/h/tool"), 1);
        assert_eq!(binds("/h/other"), 1);
    }
}
