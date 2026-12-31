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
    /// The work folders (#1293): as the tree, writable for a command that
    /// may write, their Git directories and `.writfold/` read-only.
    pub work: Vec<std::path::PathBuf>,
    /// What inside the tree and the work folders stays read-only (#1293,
    /// #1337): the Git and `.writfold/` folders of the repositories the host
    /// found in them. The folders above each are held, as above Writfold's
    /// own ([`super::own`]).
    pub keep: Vec<std::path::PathBuf>,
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

/// The descriptor of the first folder bound by descriptor: above the ones a
/// shell uses and the filter's 9.
const FIRST: usize = 10;

/// Whether a folder can be bound by an open descriptor (#1002): bubblewrap
/// 0.10 or later, and `bash` to hold descriptors above 9. Where it cannot,
/// folders are bound by path.
pub(super) fn by_descriptor() -> bool {
    static HELD: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *HELD.get_or_init(|| {
        let help = Command::new("bwrap")
            .arg("--help")
            .stderr(Stdio::null())
            .output();
        let flag =
            help.is_ok_and(|help| String::from_utf8_lossy(&help.stdout).contains("--ro-bind-fd"));
        let shell = Command::new("bash")
            .args(["-p", "-c", "exec 10</"])
            .status();
        flag && shell.is_ok_and(|status| status.success())
    })
}

/// The folders of one sandbox that are bound by descriptor, in the order of
/// their numbers.
#[derive(Default)]
struct Held(Vec<PathBuf>);

impl Held {
    /// `folder` bound at its own path, as `flag` (`--ro-bind` or `--bind`)
    /// says. It is the folder that was judged, resolved then, or the command
    /// does not run: the path is not resolved again by bubblewrap.
    fn bind(&mut self, cmd: &mut Command, flag: &str, folder: &Path) {
        self.bind_at(cmd, flag, folder, folder);
    }

    /// `from`, a real path, bound at `at`, as [`Held::bind`] binds.
    fn bind_at(&mut self, cmd: &mut Command, flag: &str, from: &Path, at: &Path) {
        if !by_descriptor() {
            cmd.arg(flag).arg(from).arg(at);
            return;
        }
        let number = FIRST.saturating_add(self.0.len()).to_string();
        cmd.arg(format!("{flag}-fd")).arg(number).arg(at);
        self.0.push(from.to_owned());
    }

    /// A tool root, read-only at its own path. A library's link to the
    /// library file beside it (#1112) is that file under the link's name;
    /// any other path that goes through a link is refused.
    fn root(&mut self, cmd: &mut Command, root: &Path) {
        let file = super::library_link(root);
        self.bind_at(cmd, "--ro-bind", file.as_deref().unwrap_or(root), root);
    }

    /// `place` kept read-only, if it exists. One that is itself a link is
    /// bound by path: the descriptor would not be at its name.
    fn keep(&mut self, cmd: &mut Command, place: &Path) {
        match std::fs::symlink_metadata(place) {
            Ok(found) if !found.is_symlink() => self.bind(cmd, "--ro-bind", place),
            _ => keep(cmd, place),
        }
    }

    /// The lines that open each folder, the script's first arguments, and
    /// see that what was opened is at that path, with no link on the way.
    fn opened(&self) -> String {
        let mut script = String::new();
        for at in 0..self.0.len() {
            let (path, number) = (at.saturating_add(1), FIRST.saturating_add(at));
            script.push_str(&format!(
                "exec {number}<\"${{{path}}}\" || {{ echo \"writfold: not run: ${{{path}}} could not be opened; the limit of open files here is $(ulimit -n)\" >&2; exit 126; }}\n[ \"$(readlink /proc/self/fd/{number})\" = \"${{{path}}}\" ] || {{ echo \"writfold: not run: ${{{path}}} does not lead where it did when this command was judged\" >&2; exit 126; }}\n"
            ));
        }
        if !self.0.is_empty() {
            script.push_str(&format!("shift {}\n", self.0.len()));
        }
        script
    }
}

/// The sandbox with the system-call filter loaded (#649): bubblewrap reads
/// the program from file descriptor 9. The shell writes the filter's bytes
/// (`printf`, in octal escapes) into a pipe, which it hands to bubblewrap as
/// 9, with the null device as the command's own input. No file holds the
/// filter. With no filter for this machine the sandbox runs as it is. The
/// same shell first opens the folders bound by descriptor, and no other
/// process of this one gets those descriptors; bubblewrap closes them.
fn filtered(cmd: Command, held: &Held) -> Command {
    let filter = super::seccomp::printf_format();
    if filter.is_none() && held.0.is_empty() {
        return cmd;
    }
    let mut script = held.opened();
    match filter {
        Some(format) => script.push_str(&format!(
            "printf '{format}' | {{ exec bwrap --seccomp 9 \"$@\" 9<&0 </dev/null; }}"
        )),
        None => script.push_str("exec bwrap \"$@\""),
    }
    let mut wrapped = match held.0.is_empty() {
        true => Command::new("sh"),
        false => {
            let mut bash = Command::new("bash");
            // Reads no start-up file and takes no function from outside.
            bash.arg("-p");
            bash
        }
    };
    wrapped.args(["-c", &script, "sh"]);
    wrapped.args(&held.0).args(cmd.get_args());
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
    /// Writable places bound over what is read-only, so they stay writable
    /// inside a read-only `.writfold/` or KB: a gate's declared outputs and
    /// its artifacts. What is kept and lies in one stays read-only.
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
    for folder in &spec.more.work {
        all.push(folder.clone());
        all.extend(super::gitdir::outside(folder));
    }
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

/// The work folders, bound as the tree is, and what in them and in the tree
/// stays read-only: `.git`, `.writfold/`, Git directories kept elsewhere and
/// the KB.
fn kept(cmd: &mut Command, held: &mut Held, spec: &Spec<'_>, own: &[PathBuf]) {
    let (tree, kb) = (spec.tree, spec.kb);
    let flag = if spec.write { "--bind" } else { "--ro-bind" };
    // A pin is writable: with a read-only call it comes before the work
    // folders, so none of them is made writable by one.
    // Also before the outputs, which cover some pins: a covered mount still
    // holds its folder, so the order among the writable binds does not
    // matter. No pin is needed after them, and none here may go.
    let holders = written(spec);
    let places: Vec<PathBuf> = own.iter().chain(&spec.more.keep).cloned().collect();
    if !spec.write {
        super::own::pin(cmd, &places, &holders);
    }
    for folder in &spec.more.work {
        held.bind(cmd, flag, folder);
    }
    if spec.write {
        super::own::pin(cmd, &places, &holders);
    }
    let places = |folder: &Path| {
        let named = [folder.join(".git"), folder.join(".writfold")];
        named.into_iter().chain(super::gitdir::outside(folder))
    };
    for place in places(tree) {
        keep(cmd, &place);
    }
    let inside = spec.more.work.iter().flat_map(|folder| places(folder));
    for place in inside.chain(spec.more.keep.iter().cloned()) {
        held.keep(cmd, &place);
    }
    // A child's own tree lies in its Git directory: the tree alone is writable
    // again there, with its `.git` and `.writfold/` kept as in any tree. Run
    // after `spec.more.work` / `spec.more.keep` so a sibling linked worktree
    // sharing the same common Git directory does not re-mount it read-only
    // (#1914).
    let inside_git = super::gitdir::outside(tree)
        .iter()
        .any(|directory| tree.starts_with(directory));
    if spec.write && inside_git {
        cmd.arg("--bind").arg(tree).arg(tree);
        for name in [".git", ".writfold"] {
            keep(cmd, &tree.join(name));
        }
    }
    match kb != tree {
        true => keep(cmd, kb),
        // A project that is its own KB: its runs' records stay read-only, as
        // a command could otherwise rewrite who said what. The rest of the KB
        // is the project's to edit. `runs/` is there when a session's command
        // starts, since the session's run is made first.
        false => keep(cmd, &kb.join("runs")),
    }
    // The KB's repository may be a linked one that lies, wherever the KB
    // does, in a folder the command writes (#1440). Elsewhere it is read-only
    // already, and keeping it would show what may be hidden.
    for place in super::gitdir::holding(kb) {
        let written = holders
            .iter()
            .any(|at| std::fs::canonicalize(at).is_ok_and(|at| place.starts_with(at)));
        if written {
            keep(cmd, &place);
        }
    }
}

/// The sandbox alone. Outside this crate a command is built by
/// [`crate::git::host::sandboxed`], which fences first what it can write.
pub(crate) fn command(spec: &Spec<'_>) -> Command {
    command_keeping(spec, &super::own::here())
}

/// Every folder the command may write.
fn written(spec: &Spec<'_>) -> Vec<PathBuf> {
    let tree = std::iter::once(spec.tree.to_owned()).chain(spec.more.work.iter().cloned());
    let mut all: Vec<PathBuf> = tree.filter(|_| spec.write).collect();
    all.extend(spec.more.write.iter().chain(spec.outputs).cloned());
    all
}

/// [`command`], keeping `own`, Writfold's own folders.
pub(super) fn command_keeping(spec: &Spec<'_>, own: &[PathBuf]) -> Command {
    let (tree, tools) = (spec.tree, spec.tools);
    super::own::make(own, &written(spec));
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
    let mut held = Held::default();
    for root in &tools.bind {
        held.root(&mut cmd, root);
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
            held.bind(&mut cmd, flag, folder);
        }
    }
    kept(&mut cmd, &mut held, spec, own);
    outputs::bind(&mut cmd, &mut held, spec);
    // After every bind, so a socket in a folder bound back is covered too.
    for socket in super::sockets::listening(&hidden, &bound(spec)) {
        cmd.arg("--ro-bind").arg("/dev/null").arg(socket);
    }
    // Last, so nothing is bound over it.
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let shown = super::own::Shown {
        folders: &bound(spec),
        hidden: home.as_deref(),
        cwd: spec.cwd,
    };
    super::own::cover(&mut cmd, own, &shown);
    cmd.arg("--chdir").arg(spec.cwd);
    let mut path: Vec<String> = tools.path.iter().map(|p| p.display().to_string()).collect();
    path.push("/usr/local/bin:/usr/bin:/bin".into());
    cmd.args(["--clearenv", "--setenv", "PATH", &path.join(":")]);
    for (name, value) in tools.env.iter().chain(spec.env) {
        cmd.args(["--setenv", name, value]);
    }
    cmd.args(["--setenv", "LANG", "C.UTF-8", "--setenv", "HOME", "/tmp"]);
    cmd.args(spec.argv);
    let mut cmd = filtered(cmd, &held);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

/// An empty bubblewrap worker sandbox with nothing granted (#1863, #1864):
/// unshared namespaces, cleared environment, no network, no home, no work
/// tree, no KB, and only read-only system libraries plus the worker binary
/// itself. Communicates solely over inherited stdin/stdout pipes.
pub fn empty_worker(exe: &Path, args: &[String]) -> Command {
    let mut cmd = Command::new("bwrap");
    cmd.args(["--die-with-parent", "--new-session", "--unshare-all"]);
    for dir in ["/usr", "/lib", "/lib64"] {
        let path = Path::new(dir);
        if path.exists() {
            cmd.arg("--ro-bind").arg(path).arg(path);
        }
    }
    cmd.arg("--ro-bind").arg(exe).arg("/compose-worker");
    cmd.args([
        "--dev",
        "/dev",
        "--proc",
        "/proc",
        "--tmpfs",
        "/tmp",
        "--chdir",
        "/tmp",
        "--clearenv",
        "--setenv",
        "LANG",
        "C.UTF-8",
        "--",
        "/compose-worker",
    ]);
    cmd.args(args);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

mod outputs;
#[cfg(test)]
mod tests;
