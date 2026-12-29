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
            Self::Reads | Self::Sync => None,
            Self::Tree(programs) | Self::Writes(programs) | Self::Refresh(programs) => {
                Some(programs)
            }
        }
    }
}

const READS: [&str; 14] = [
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
];

const TREE: [&str; 6] = [
    "check-ignore",
    "diff",
    "hash-object",
    "ls-files",
    "status",
    "check-attr",
];

const WRITES: [&str; 17] = [
    "add",
    "apply",
    "checkout",
    "config",
    "init",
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
    if !matches!(does, Does::Writes(_) | Does::Sync)
        && let Some(one) = options.iter().find(|one| does_more(one))
    {
        return Err(Refused::Call(format!("{does:?} does not pass {one}")));
    }
    if does == Does::Sync {
        sync_arguments(subcommand, args)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_subcommand_runs_only_where_the_table_has_it() {
        let kinds = [
            Does::Reads,
            Does::Tree(Programs::Off),
            Does::Writes(Programs::Off),
        ];
        for does in kinds {
            for subcommand in list(does) {
                for other in kinds {
                    // `hash-object` hashes handed bytes or a file's, and
                    // stores them; `config` and `status` also appear in
                    // `Writes` strictly for #1781's untracked cache setup.
                    let shared = *subcommand == "hash-object"
                        || (*subcommand == "config"
                            && matches!(other, Does::Reads | Does::Writes(_)))
                        || (*subcommand == "status"
                            && matches!(other, Does::Tree(_) | Does::Writes(_)));
                    let listed = other == does || shared;
                    assert_eq!(
                        allowed(other, subcommand).is_ok(),
                        listed,
                        "{other:?} {subcommand}"
                    );
                }
            }
            for never in ["push", "fetch", "clone", "-c", "--git-dir", "!sh"] {
                assert!(allowed(does, never).is_err(), "{does:?} {never}");
            }
        }
    }

    #[test]
    fn a_read_does_not_write_through_its_arguments() {
        let ask = |does, sub, args: &[&str]| {
            let args: Vec<OsString> = args.iter().map(OsString::from).collect();
            arguments(does, sub, &args).is_ok()
        };
        assert!(ask(Does::Reads, "config", &["--get", "a.b"]));
        assert!(!ask(Does::Reads, "config", &["a.b", "c"]));
        assert!(ask(
            Does::Writes(Programs::Off),
            "config",
            &["--local", "core.untrackedCache", "true"]
        ));
        assert!(!ask(
            Does::Writes(Programs::Off),
            "config",
            &["--local", "core.fsmonitor", "evil"]
        ));
        assert!(ask(Does::Reads, "symbolic-ref", &["--short", "-q", "HEAD"]));
        assert!(!ask(Does::Reads, "symbolic-ref", &["HEAD", "refs/heads/x"]));
        assert!(ask(
            Does::Reads,
            "hash-object",
            &["--stdin", "--no-filters"]
        ));
        assert!(!ask(Does::Reads, "hash-object", &["--stdin-paths"]));
        assert!(!ask(Does::Tree(Programs::Off), "hash-object", &["-w", "f"]));
        let refresh = Does::Refresh(Programs::Off);
        assert!(ask(refresh, "update-index", &["-q", "--refresh"]));
        assert!(!ask(refresh, "update-index", &["--add", "f"]));
        let diff = |arg| ask(Does::Tree(Programs::Off), "diff", &[arg]);
        for more in [
            "--output=f",
            "--outp=f",
            "--ext-diff",
            "--textc",
            "--filters",
            "--show-sig",
            "--submodule=diff",
            "--format=%G?",
            "--ignore-submodules=none",
            "--ignore-sub=untracked",
        ] {
            assert!(!diff(more), "{more}");
        }
        for fine in [
            "--no-ext-diff",
            "--no-textconv",
            "--ignore-submodules=all",
            "--ignore-space-change",
            "--output-indicator-new=+",
            "--show-toplevel",
            "--submodule=short",
            "--text",
            "--filter=blob:none",
            "100%Good.txt",
        ] {
            assert!(diff(fine), "{fine}");
        }
        assert!(diff("--") && ask(Does::Reads, "log", &["--", "--output"]));
        assert!(!ask(
            Does::Writes(Programs::Off),
            "switch",
            &["--ignore-submodules=none"]
        ));
    }

    #[test]
    fn update_ref_only_makes_a_new_branch() {
        let does = Does::Writes(Programs::Off);
        let ask = |args: &[&str]| {
            let args: Vec<OsString> = args.iter().map(OsString::from).collect();
            arguments(does, "update-ref", &args).is_ok()
        };
        assert!(ask(&["refs/heads/topic", "abc", ""]));
        for args in [
            &["refs/heads/topic", "abc"][..],
            &["refs/heads/topic", "abc", "def"],
            &["refs/tags/v1", "abc", ""],
            &["HEAD", "abc", ""],
            &["-d", "refs/heads/topic", ""],
        ] {
            assert!(!ask(args), "{args:?}");
        }
    }
}
