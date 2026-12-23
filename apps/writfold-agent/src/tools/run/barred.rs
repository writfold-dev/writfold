//! The words of a `run` that was refused, or whose program is not there.
use super::sandbox;
use crate::roots::{Met, Roots, Shared};
use std::path::{Path, PathBuf};
use writfold_core::native::run::Barred;
use writfold_harness::id::CallId;

/// The way to a toolchain the sandbox hides.
pub(super) const TOOL_ROOTS: &str = "next: tell the operator which folder the program needs: they list it under `[run] tools` in .writfold/harness.toml and start once with `writfold-agent --accept-tool-roots`";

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

/// `npm` installed under home keeps its own files in the `lib` beside it,
/// which may not be shown (#1112): what is missing, in one line.
pub(super) fn no_npm(words: Option<&[String]>, roots: &Roots, home: Option<&Path>) -> String {
    let name = words.and_then(<[String]>::first);
    let Some((name, home)) = name.filter(|n| *n == "npm" || *n == "npx").zip(home) else {
        return String::new();
    };
    let home = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_owned());
    let real = sandbox::find(name, &sandbox::dirs(roots))
        .and_then(|file| std::fs::canonicalize(file).ok());
    let lib = real
        .filter(|real| real.starts_with(&home))
        .and_then(|real| {
            let holds = |lib: &&Path| real.starts_with(lib.join("node_modules/npm"));
            real.ancestors().find(holds).map(Path::to_owned)
        });
    match lib.filter(|lib| !roots.bind.iter().any(|shown| lib.starts_with(shown))) {
        Some(lib) => format!(
            "\nnote: {name} cannot run here yet: it needs files in {}, which is not shown to commands (writfold-dev/writfold#1112)\n",
            crate::roots::shown(&lib, &home)
        ),
        None => String::new(),
    }
}

/// The next rung, said in the refusal: a call never widens by itself, and
/// the operator's approval of the exact call is what a rung above standing
/// needs; without it a rung is refused with the way to ask.
pub(super) fn said(why: Barred) -> String {
    let wait = "it needs the operator's approval of this exact call";
    match why {
        Barred::ReadOnly => "refused: a read-only worker runs no command".into(),
        Barred::NoShell => "refused: this agent holds no shell grant".into(),
        Barred::Write => format!("refused: the command asked to write and this agent holds no write grant; {wait}\nnext: run it without \"write\", or tell the operator which command to run"),
        Barred::Network => format!("refused: the command asked for the network and this agent holds no network grant; {wait}\nnext: run it without \"network\", or tell the operator which command to run"),
        Barred::Folder => format!("refused: the call names folders beyond the work tree; {wait}\nnext: run it inside the work tree, or tell the operator which folders it needs"),
        Barred::Outside => format!("refused: the call asked to run outside the sandbox; {wait}\nnext: run it inside the sandbox, or tell the operator which command to run"),
        Barred::Uncontained => "refused: containment (bubblewrap with user namespaces) is not available here, and a command runs uncontained only when the call asks for \"outside\" and the operator approves it\nnext: ask with \"outside\": true and a \"why\", which needs the operator's approval".into(),
    }
}
