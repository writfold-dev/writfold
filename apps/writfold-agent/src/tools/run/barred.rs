//! The words of a `run` that was refused, or whose program is not there.
use super::{args, sandbox};
use crate::roots::{Met, Roots, Shared};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use writfold_core::guard::Fact;
use writfold_core::native::authority::{self, Bind, Effect, NoStart, Start};
use writfold_harness::id::CallId;
use writfold_harness::tool::Allowed;

/// The way to a toolchain the sandbox hides.
pub(super) const TOOL_ROOTS: &str = "next: tell the operator which folder the program needs: they list it under `[run] tools` in .writfold/harness.toml and start once with `writfold --accept-tool-roots`";

/// A program the sandbox's path does not have (#907): where it is on this
/// machine, if anywhere, and what would show it to a command (#956).
pub(super) fn missing(call: CallId, name: &str, shared: &Shared) -> String {
    let roots = shared.now();
    let own = std::env::var_os("PATH").unwrap_or_default();
    let own: Vec<_> = std::env::split_paths(&own).collect();
    let dirs: Vec<String> = (sandbox::dirs(&roots).iter())
        .map(|dir| dir.display().to_string())
        .collect();
    let dirs = dirs.join(", ");
    let Some(file) = sandbox::find(name, &own) else {
        return format!(
            "error: no program named {name} is on the sandbox's path ({dirs}) or on the operator's\nnext: use another program, or tell the operator to install {name}\n"
        );
    };
    let next = match shared.met(call, name, &file) {
        Met::Asking(folders) => format!(
            "the operator is being asked to show {} to commands\nnext: do not ask for it yourself; run the same command again after other work, and tell the operator if it still is not found",
            listed(&folders)
        ),
        Met::Hidden(folders) => {
            let quoted: Vec<String> = (folders.iter())
                .map(|f| format!("\"{}\"", f.display()))
                .collect();
            format!(
                "next: ask again with \"read\": [{}] and a \"why\", which needs the operator's approval of that call\n{TOOL_ROOTS}",
                quoted.join(", ")
            )
        }
        Met::Nothing => TOOL_ROOTS.to_owned(),
    };
    format!(
        "error: {name} is not on the sandbox's path ({dirs}); it is at {}, which the sandbox does not show\n{next}\n",
        file.display()
    )
}

fn listed(folders: &[PathBuf]) -> String {
    let all: Vec<String> = folders.iter().map(|f| f.display().to_string()).collect();
    all.join(" and ")
}

/// The variable that names where a known program keeps its sign-in or
/// settings.
const HOMES: [(&str, &str); 4] = [
    ("gh", "GH_CONFIG_DIR"),
    ("cargo", "CARGO_HOME"),
    ("rustc", "RUSTUP_HOME"),
    ("rustup", "RUSTUP_HOME"),
];

/// What the loader says for a library it cannot find.
const UNLOADED: &str = ": error while loading shared libraries: ";

/// The program and the library the first such line of a result names.
pub(super) fn unloaded(text: &str) -> Option<(&str, &str)> {
    text.lines().find_map(|line| {
        let (program, rest) = line.split_once(UNLOADED)?;
        let name = program.rsplit('/').next().filter(|name| !name.is_empty())?;
        Some((name, rest.split_once(':')?.0))
    })
}

/// What Chromium says when its own sandbox cannot start (#1317).
const NO_BROWSER_SANDBOX: &str = "No usable sandbox!";

/// The note for a browser that did not start for want of its own sandbox,
/// which makes new namespaces that the filter refuses.
pub(super) fn browser(text: &str) -> &'static str {
    match text.contains(NO_BROWSER_SANDBOX) {
        true => {
            "\nnote: the browser's own sandbox needs new namespaces, which commands are not given; start it with --no-sandbox (Playwright and Puppeteer: the launch option that turns the Chromium sandbox off). This command is contained already: a page that took over the browser would have only what the command has\n"
        }
        false => "",
    }
}

/// A program that started and could not load a library (#1062): when it is
/// installed under home, the folders that would show it, and the box.
pub(super) fn library(call: CallId, (name, library): (&str, &str), shared: &Shared) -> String {
    let roots = shared.now();
    let own = std::env::var_os("PATH").unwrap_or_default();
    let own: Vec<_> = std::env::split_paths(&own).collect();
    let file = sandbox::find(name, &sandbox::dirs(&roots)).or_else(|| sandbox::find(name, &own));
    let Some(file) = file else {
        return String::new();
    };
    let next = match shared.met(call, name, &file) {
        Met::Asking(folders) => format!(
            "the operator is being asked to show {} to commands\nnext: run the same command again after other work, and tell the operator if it still fails",
            listed(&folders)
        ),
        Met::Hidden(folders) => format!("commands cannot see {}\n{TOOL_ROOTS}", listed(&folders)),
        Met::Nothing => return String::new(),
    };
    let name = crate::tools::run::said::plain(name);
    let library = crate::tools::run::said::plain(library);
    format!("\nnote: {name} started and could not load {library}; {next}\n")
}

/// What to add when a known program from a root under home failed: the home
/// folder is hidden, so it ran without what it keeps there.
pub(super) fn no_sign_in(words: Option<&[String]>, roots: &Roots) -> String {
    let Some(name) = words.and_then(<[String]>::first) else {
        return String::new();
    };
    let Some((_, variable)) = HOMES.iter().find(|(known, _)| known == name) else {
        return String::new();
    };
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return String::new();
    };
    // It was told where to look, so it did not run without it.
    if roots.env.iter().any(|(set, _)| set == variable) {
        return String::new();
    }
    match sandbox::find(name, &sandbox::dirs(roots)) {
        Some(file) if file.starts_with(&home) => format!(
            "\nnote: {name} ran from {}, and the home folder is hidden, so it had no sign-in or settings from there; `{variable}` under `[run] env` passes where it keeps them\n",
            crate::roots::shown(&file, &home)
        ),
        _ => String::new(),
    }
}

/// Why a command could not start from its held effects (#1352).
pub(super) fn said(why: NoStart) -> String {
    match why {
        NoStart::NotHeld => "error: not run: the call's effects were not judged".into(),
        NoStart::Uncontained => "refused: containment (bubblewrap with user namespaces) is not available here, and a command runs uncontained only when the call asks for \"outside\" and the operator approves it\nnext: ask with \"outside\": true and a \"why\", which needs the operator's approval".into(),
    }
}

const WAIT: &str = "it needs the operator's approval of this exact call";

fn write_barred() -> String {
    format!(
        "refused: the command asked to write and this agent holds no write grant; {WAIT}\nnext: run it without \"write\", or tell the operator which command to run"
    )
}

fn network_barred() -> String {
    format!(
        "refused: the command asked for the network and this agent holds no network grant; {WAIT}\nnext: run it without \"network\", or tell the operator which command to run"
    )
}

fn folder_barred() -> String {
    format!(
        "refused: the call names folders beyond the work tree; {WAIT}\nnext: run it inside the work tree, or tell the operator which folders it needs"
    )
}

fn outside_barred(args: &str) -> String {
    let next = writfold_harness::rung::next(args);
    let next = next
        .as_deref()
        .unwrap_or("run it inside the sandbox, or tell the operator which command to run");
    format!("refused: the call asked to run outside the sandbox; {WAIT}\nnext: {next}")
}

fn intern(table: &mut BTreeMap<String, u64>, words: &[String]) -> Vec<u64> {
    words
        .iter()
        .map(|word| match table.get(word) {
            Some(number) => *number,
            None => {
                let number = u64::try_from(table.len()).unwrap_or(u64::MAX);
                table.insert(word.clone(), number);
                number
            }
        })
        .collect()
}

/// What `authority::binds` admitted for one `run` call, with the interning
/// table used to check resolved beyond-tree folders against `binds`.
pub(super) struct Access {
    pub write: bool,
    pub network: bool,
    pub open: bool,
    held_write: bool,
    uncontained: bool,
    binds: Vec<Bind>,
    names: BTreeMap<String, u64>,
}

impl Access {
    /// Judge `want` against `allowed.held` through `authority::binds` (#1352):
    /// refuse any asked rung (`outside`, `write`, `network`) that is not held.
    pub(super) fn of(
        want: &args::Asked,
        args: &str,
        writes_work: bool,
        (allowed, contained): (&Allowed, Fact),
    ) -> Result<Self, String> {
        let mut names = BTreeMap::new();
        let effects: Vec<Effect> = (allowed.held.iter())
            .map(|want| Effect {
                act: want.act,
                at: want.at,
                name: intern(&mut names, &want.name),
                call: 0,
            })
            .collect();
        let (write, network, binds, uncontained) = match authority::binds(&effects, contained) {
            Start::Free => {
                return Ok(Self {
                    write: true,
                    network: true,
                    open: true,
                    held_write: true,
                    uncontained: false,
                    binds: Vec::new(),
                    names,
                });
            }
            Start::Refused(NoStart::NotHeld) => return Err(said(NoStart::NotHeld)),
            Start::Contained {
                write,
                network,
                binds,
            } => (write, network, binds, false),
            Start::Refused(NoStart::Uncontained) => match authority::binds(&effects, Fact::Met) {
                Start::Contained {
                    write,
                    network,
                    binds,
                } => (write, network, binds, true),
                Start::Refused(why) => return Err(said(why)),
                Start::Free => return Err(said(NoStart::Uncontained)),
            },
        };
        if want.outside {
            return Err(outside_barred(args));
        }
        if want.write && !write {
            return Err(write_barred());
        }
        if want.network && !network {
            return Err(network_barred());
        }
        Ok(Self {
            write: write && (want.write || writes_work || allowed.open),
            network,
            open: false,
            held_write: write,
            uncontained,
            binds,
            names,
        })
    }

    /// Every folder in `more` must be held in `binds` (or in the tree/work
    /// folders, with `write` when writable), and containment must be present
    /// when running contained.
    pub(super) fn check_folders(
        &mut self,
        more: &sandbox::Folders,
        tree: &Path,
        work: &crate::work::Folders,
    ) -> Result<(), String> {
        if self.open {
            return Ok(());
        }
        for path in &more.read {
            self.check_one(path, false, tree, work)?;
        }
        for path in &more.write {
            self.check_one(path, true, tree, work)?;
        }
        if self.uncontained {
            return Err(said(NoStart::Uncontained));
        }
        Ok(())
    }

    fn check_one(
        &mut self,
        path: &Path,
        for_write: bool,
        tree: &Path,
        work: &crate::work::Folders,
    ) -> Result<(), String> {
        if path.starts_with(tree) || work.holding(path).is_some() {
            return if for_write && !self.held_write {
                Err(write_barred())
            } else {
                Ok(())
            };
        }
        let parts = crate::tools::effects::places::parts(path);
        let nums = intern(&mut self.names, &parts);
        let held = self.binds.iter().any(|bind| {
            (!for_write || bind.write)
                && (bind.path == nums || (!bind.path.is_empty() && nums.starts_with(&bind.path)))
        });
        if held { Ok(()) } else { Err(folder_barred()) }
    }

    #[cfg(test)]
    pub(super) fn finish(self) -> Result<(bool, bool, bool), String> {
        if self.uncontained {
            return Err(said(NoStart::Uncontained));
        }
        Ok((self.write, self.network, self.open))
    }
}
