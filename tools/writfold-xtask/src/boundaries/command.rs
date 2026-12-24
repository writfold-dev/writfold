//! `writfold-xtask boundaries`: the check alone, without Cargo, and
//! `--lower`.
use super::{FILE, Member, Outcome, UNSEEN, check, list};
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

const USAGE: &str =
    "usage: writfold-xtask boundaries [--root PATH] [--crate NAME] [--report PATH] [--lower]";

pub fn run(mut args: impl Iterator<Item = String>) -> Result<bool, String> {
    let mut options = BTreeMap::new();
    let mut lower = false;
    while let Some(key) = args.next() {
        match key.as_str() {
            "--lower" => lower = true,
            "--root" | "--crate" | "--report" => {
                let value = args.next().ok_or(USAGE)?;
                options.insert(key, value);
            }
            _ => return Err(USAGE.into()),
        }
    }
    let root = options.get("--root").map_or(".", String::as_str);
    let root = fs::canonicalize(root).map_err(|error| format!("{root}: {error}"))?;
    let only = options.get("--crate");
    let mut members = members(&root)?;
    members.retain(|member| only.is_none_or(|name| &member.name == name));
    if members.is_empty() {
        return Err(format!("no crate to check under {}", root.display()));
    }
    if lower {
        lower_list(&root, &members, only.is_none())?;
    }
    let outcome = check(&root, &members, only.is_none())?;
    print(&outcome).map_err(|error| error.to_string())?;
    let success = outcome.diagnostics.is_empty();
    if let Some(report) = options.get("--report") {
        let text = serde_json::to_vec_pretty(&json!({"schema":1,"complete":true,
            "success":success,"scope":"component boundaries inside each crate",
            "summaries":outcome.summaries,"unseen":UNSEEN,
            "diagnostics":outcome.diagnostics}))
        .map_err(|error| error.to_string())?;
        fs::write(report, text).map_err(|error| error.to_string())?;
    }
    Ok(success)
}

/// Summaries, then each finding as `path:line: message`.
pub fn print(outcome: &Outcome) -> io::Result<()> {
    let mut out = io::stdout().lock();
    for summary in &outcome.summaries {
        writeln!(out, "boundaries: {summary}")?;
    }
    if !outcome.summaries.is_empty() {
        writeln!(out, "boundaries: {UNSEEN}")?;
    }
    let mut errors = io::stderr().lock();
    for finding in &outcome.diagnostics {
        let text = |key: &str| finding[key].as_str().unwrap_or_default().to_owned();
        writeln!(
            errors,
            "{}:{}: [{}] {}",
            text("path"),
            finding["line"],
            text("rule"),
            text("message")
        )?;
    }
    Ok(())
}

/// The crates of the three source trees; a directory with a manifest is
/// named for its package (xtask's placement rule).
fn members(root: &Path) -> Result<Vec<Member>, String> {
    let mut members = Vec::new();
    for tree in ["apps", "crates", "tools"] {
        let Ok(entries) = fs::read_dir(root.join(tree)) else {
            continue;
        };
        for entry in entries {
            let directory: PathBuf = entry.map_err(|error| error.to_string())?.path();
            if let Some(name) = directory.file_name().and_then(|n| n.to_str())
                && directory.join("Cargo.toml").is_file()
            {
                let name = name.to_owned();
                members.push(Member { name, directory });
            }
        }
    }
    members.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(members)
}

fn lower_list(root: &Path, members: &[Member], whole: bool) -> Result<(), String> {
    let path = root.join(FILE);
    let text = fs::read_to_string(&path).map_err(|error| format!("{FILE}: {error}"))?;
    let plans = list::read(&text)?;
    let outcome = check(root, members, whole)?;
    let (lowered, changed) = list::lowered(&text, &plans, |name, from, to| {
        members.iter().any(|m| m.name == name).then(|| {
            let key = (name.to_owned(), from.to_owned(), to.to_owned());
            outcome.against.get(&key).copied().unwrap_or(0)
        })
    });
    if changed > 0 {
        fs::write(&path, lowered).map_err(|error| error.to_string())?;
    }
    writeln!(
        io::stdout(),
        "boundaries: {changed} rows lowered or removed"
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}
