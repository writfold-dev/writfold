//! What a call says it does, and the subcommands each may run.
use super::Refused;
use std::ffi::OsString;

/// What the programs a configuration names get to do in a call that reads
/// or writes the work tree. Hooks the configuration declares are off in
/// all of them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Programs {
    /// Every filter is switched off: the call reads each file as it is.
    Off,
    /// Filters run, after the configuration was read and refused if it
    /// names a program that is a file inside the work tree.
    Checked,
    /// Filters run as the configuration has them, wherever their files
    /// lie: for a caller whose authority has nothing contained.
    Unchecked,
    /// As [`Programs::Checked`], where open would have run them but a
    /// command of the session has written from the sandbox: the refusal
    /// says so.
    CheckedAfterSandbox,
}

/// What a call does. It decides what may run.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Does {
    /// Reads refs, objects and settings: no file of the work tree.
    Reads,
    /// Reads the work tree.
    Tree(Programs),
    /// Writes the index, a ref, an object or the work tree.
    Writes(Programs),
    /// Writes what the index stores of each file and nothing else: the one
    /// `update-index -q --refresh`.
    Refresh(Programs),
    /// KB sync (`writfold kb sync`, #1778): fetch, merge (never rebase),
    /// push (never forced), and `maintenance run --auto`.
    Sync,
    /// Host `push` tool (#858): one non-forced branch push, `remote` lookup,
    /// and `ls-remote` verification, with hooks off and no terminal prompt.
    Push,
}

impl Does {
    /// What a command that only reads does: it reads the work tree when
    /// `subcommand` does, and then the programs get what `programs` says.
    /// Never a write.
    pub fn reading(subcommand: &str, args: &[&str], programs: Programs) -> Self {
        let bytes = subcommand == "hash-object" && args.contains(&"--no-filters");
        match TREE.contains(&subcommand) && !bytes {
            true => Self::Tree(programs),
            false => Self::Reads,
        }
    }

    pub(super) fn programs(self) -> Option<Programs> {
        match self {
            Self::Reads | Self::Sync | Self::Push => None,
            Self::Tree(programs) | Self::Writes(programs) | Self::Refresh(programs) => {
                Some(programs)
            }
        }
    }
}

const READS: [&str; 16] = [
    "blame",
    "cat-file",
    "check-ref-format",
    "config",
    "diff-tree",
    "for-each-ref",
    "hash-object",
    "log",
    "ls-tree",
    "merge-base",
    "rev-list",
    "rev-parse",
    "show-ref",
    "symbolic-ref",
    "var",
    "worktree",
];

const TREE: [&str; 6] = [
    "check-ignore",
    "diff",
    "hash-object",
    "ls-files",
    "status",
    "check-attr",
];

const WRITES: [&str; 19] = [
    "add",
    "apply",
    "checkout",
    "config",
    "init",
    "merge",
    "merge-tree",
    "reset",
    "commit",
    "commit-tree",
    "fast-import",
    "hash-object",
    "read-tree",
    "status",
    "switch",
    "update-index",
    "update-ref",
    "worktree",
    "write-tree",
];

const PUSH: [&str; 3] = ["ls-remote", "push", "remote"];

const SYNC: [&str; 16] = [
    "cat-file",
    "config",
    "diff-tree",
    "fetch",
    "for-each-ref",
    "ls-files",
    "maintenance",
    "merge",
    "merge-base",
    "push",
    "remote",
    "rev-list",
    "rev-parse",
    "show-ref",
    "symbolic-ref",
    "update-ref",
];

fn list(does: Does) -> &'static [&'static str] {
    match does {
        Does::Reads => &READS,
        Does::Tree(_) => &TREE,
        Does::Writes(_) => &WRITES,
        Does::Refresh(_) => &["update-index"],
        Does::Sync => &SYNC,
        Does::Push => &PUSH,
    }
}

pub(super) fn allowed(does: Does, subcommand: &str) -> Result<(), Refused> {
    match list(does).contains(&subcommand) {
        true => Ok(()),
        false => Err(Refused::Call(format!("{does:?} does not run {subcommand}"))),
    }
}

/// Whether `arg` is `full`, or shortened as Git takes it.
fn shortens(arg: &str, full: &str) -> bool {
    let name = arg.split('=').next().unwrap_or_default();
    name.len() >= 4 && name.starts_with("--") && full.starts_with(name)
}

/// Whether `arg` could have a call look into a submodule.
fn looks_in(arg: &str) -> bool {
    let left_alone = matches!(
        arg,
        "--ignore-submodules=dirty" | "--ignore-submodules=all" | "--ignore-submodules"
    );
    shortens(arg, "--ignore-submodules") && !left_alone
}

/// Whether `arg` has a reading command write a file, run a program or read
/// more than it says.
fn does_more(arg: &str) -> bool {
    const MORE: [&str; 6] = [
        "--output",
        "--ext-diff",
        "--textconv",
        "--filters",
        "--show-signature",
        "--submodule",
    ];
    // The one form that only names the commits.
    if arg == "--submodule=short" {
        return false;
    }
    // Options of their own, not these cut short.
    if arg == "--text" || arg.starts_with("--filter=") {
        return false;
    }
    // A signature is asked for by a format, which an option gives.
    let signs = arg.starts_with('-') && arg.contains("%G");
    signs || MORE.iter().any(|full| shortens(arg, full))
}

/// `refs/heads/NAME VALUE ""`: a ref under `refs/heads/` that must not be
/// there.
fn new_branch(args: &[OsString]) -> bool {
    matches!(args, [name, _, old]
        if name.as_encoded_bytes().starts_with(b"refs/heads/") && old.is_empty())
}

/// `-m MESSAGE --stdin`: the transaction Writfold itself writes.
fn from_input(args: &[OsString]) -> bool {
    matches!(args, [flag, _, stdin] if flag == "-m" && stdin == "--stdin")
}

/// What the subcommand's name alone does not say.
pub(super) fn arguments(does: Does, subcommand: &str, args: &[OsString]) -> Result<(), Refused> {
    let has = |one: &str| args.iter().any(|arg| arg == one);
    let plain = (args.iter())
        .filter(|arg| !arg.as_encoded_bytes().starts_with(b"-"))
        .count();
    let options: Vec<_> = (args.iter())
        .take_while(|arg| *arg != "--")
        .map(|arg| arg.to_string_lossy())
        .collect();
    if let Some(one) = options.iter().find(|one| looks_in(one)) {
        return Err(Refused::Call(format!("no call passes {one}")));
    }
    if !matches!(does, Does::Writes(_) | Does::Sync | Does::Push)
        && let Some(one) = options.iter().find(|one| does_more(one))
    {
        return Err(Refused::Call(format!("{does:?} does not pass {one}")));
    }
    if does == Does::Sync {
        sync_arguments(subcommand, args)?;
    }
    if does == Does::Push {
        push_arguments(subcommand, args)?;
    }
    // Only a branch that is not there yet is made with it, a transaction is
    // read from stdin (#1724), or Sync updates its own `refs/writfold/pushed/`.
    if subcommand == "update-ref"
        && !new_branch(args)
        && !from_input(args)
        && !(does == Does::Sync && is_sync_pushed_ref(args))
    {
        return Err(Refused::Call(
            "update-ref only makes a new branch or reads a transaction".to_owned(),
        ));
    }
    let writes = match (does, subcommand) {
        (Does::Reads | Does::Sync, "config") => !["--list", "--get", "--get-regexp", "--get-all"]
            .iter()
            .any(|one| has(one)),
        // Writing config is restricted strictly to enabling core.untrackedCache (#1781).
        (Does::Writes(_), "config") => args != ["--local", "core.untrackedCache", "true"],
        // `merge` is restricted strictly to fast-forward only (`forward` tool, #1313).
        (Does::Writes(_), "merge") => !is_ff_only_merge(args),
        // `merge-tree` is restricted to off-ref `--write-tree --name-only` (#1738).
        (Does::Writes(_), "merge-tree") => {
            args.len() != 4 || args[0] != "--write-tree" || args[1] != "--name-only"
        }
        // `worktree` under Reads only lists registered worktrees (#1738).
        (Does::Reads, "worktree") => args != ["list", "--porcelain"],
        (Does::Writes(_), "status") => {
            args != [
                "--ignore-submodules=dirty",
                "--porcelain=v2",
                "-z",
                "--untracked-files=normal",
                "--no-renames",
            ]
        }
        (Does::Reads, "symbolic-ref") => plain > 1 || has("-d") || has("--delete"),
        // Only bytes that were handed to it, as they are.
        (Does::Reads, "hash-object") => !has("--no-filters") || has("-w"),
        (Does::Tree(_), "hash-object") => has("-w"),
        (Does::Refresh(_), _) => args != ["-q", "--refresh"],
        _ => false,
    };
    match writes {
        true => Err(Refused::Call(format!(
            "{does:?} does not run {subcommand} with these arguments"
        ))),
        false => Ok(()),
    }
}

/// Argument invariants for [`Does::Sync`]: never force-push, never mirror/prune,
/// and `maintenance` runs only `run --auto`.
fn sync_arguments(subcommand: &str, args: &[OsString]) -> Result<(), Refused> {
    match subcommand {
        "push" => {
            for arg in args {
                let s = arg.to_string_lossy();
                if matches!(
                    s.as_ref(),
                    "-f" | "--force" | "--mirror" | "--prune" | "--all"
                ) || s.starts_with("--force")
                    || s.starts_with('+')
                {
                    return Err(Refused::Call(format!("kb sync push never passes {s}")));
                }
            }
        }
        "ls-files" => {
            if args != ["-u"] {
                return Err(Refused::Call("kb sync ls-files runs only `-u`".to_owned()));
            }
        }
        "maintenance" => {
            if args != ["run", "--auto"] {
                return Err(Refused::Call(
                    "kb sync maintenance runs only `run --auto`".to_owned(),
                ));
            }
        }
        "remote" => {
            if args.first().and_then(|a| a.to_str()) != Some("get-url") {
                return Err(Refused::Call(
                    "kb sync remote runs only `get-url`".to_owned(),
                ));
            }
        }
        "symbolic-ref" => {
            let plain = args
                .iter()
                .filter(|a| !a.as_encoded_bytes().starts_with(b"-"))
                .count();
            if plain > 1 || args.iter().any(|a| a == "-d" || a == "--delete") {
                return Err(Refused::Call("kb sync symbolic-ref only reads".to_owned()));
            }
        }
        _ => {}
    }
    Ok(())
}

fn is_sync_pushed_ref(args: &[OsString]) -> bool {
    args.len() == 2
        && args[0]
            .to_str()
            .is_some_and(|r| r.starts_with("refs/writfold/pushed/"))
}

/// Only `--ff-only` (optionally `-q`) followed by one non-option commit/ref (#1313).
fn is_ff_only_merge(args: &[OsString]) -> bool {
    let words: Vec<&str> = args.iter().filter_map(|a| a.to_str()).collect();
    if words.len() != args.len() {
        return false;
    }
    match words.as_slice() {
        ["--ff-only", target] | ["--ff-only", "-q", target] => {
            !target.is_empty() && !target.starts_with('-')
        }
        _ => false,
    }
}

/// Argument invariants for [`Does::Push`] (#858): never force-push, never
/// mirror/prune/delete, and `push` sends exactly one `refs/heads/B:refs/heads/B`.
fn push_arguments(subcommand: &str, args: &[OsString]) -> Result<(), Refused> {
    match subcommand {
        "push" => {
            for arg in args {
                let s = arg.to_string_lossy();
                if matches!(
                    s.as_ref(),
                    "-f" | "--force" | "--mirror" | "--prune" | "--all" | "-d" | "--delete"
                ) || s.starts_with("--force")
                    || s.starts_with('+')
                    || s.starts_with(':')
                {
                    return Err(Refused::Call(format!("host push never passes {s}")));
                }
            }
            let plain: Vec<&str> = args
                .iter()
                .filter_map(|a| a.to_str())
                .filter(|s| !s.starts_with('-'))
                .collect();
            let valid = matches!(
                plain.as_slice(),
                [remote, refspec]
                    if !remote.is_empty()
                        && refspec.starts_with("refs/heads/")
                        && refspec
                            .split_once(':')
                            .is_some_and(|(lhs, rhs)| lhs == rhs)
            );
            if !valid {
                return Err(Refused::Call(
                    "host push sends only REMOTE refs/heads/BRANCH:refs/heads/BRANCH".to_owned(),
                ));
            }
        }
        "remote" => {
            let ok = args.is_empty() || (args.len() == 2 && args[0].to_str() == Some("get-url"));
            if !ok {
                return Err(Refused::Call(
                    "host push remote only lists remotes or runs `get-url`".to_owned(),
                ));
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests;
