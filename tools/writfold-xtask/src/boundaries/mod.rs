//! Component boundaries inside a crate (#1389). `boundaries.toml` orders
//! the modules of every crate; a reference against that order is refused
//! unless listed with its count, and a listed count may only fall.
mod command;
mod git;
mod graph;
mod judge;
mod list;
mod measure;
mod refs;
mod renames;
mod resolve;
#[cfg(test)]
mod tests;
mod tokens;
mod tree;

pub use command::run;

/// The check as part of `quality`, over the workspace Cargo names.
pub fn quality(root: &Path, metadata: &Value, diagnostics: &mut Vec<Value>) -> Result<(), String> {
    let ids = metadata["workspace_members"]
        .as_array()
        .ok_or("members absent")?;
    let mut members = Vec::new();
    for package in metadata["packages"].as_array().ok_or("packages absent")? {
        if ids.contains(&package["id"]) {
            let manifest = package["manifest_path"].as_str().ok_or("manifest absent")?;
            let directory = Path::new(manifest).parent().ok_or("manifest directory")?;
            let name = package["name"].as_str().ok_or("package name absent")?;
            members.push(Member {
                name: name.to_owned(),
                directory: directory.to_path_buf(),
            });
        }
    }
    let outcome = check(root, &members, true)?;
    command::print(&outcome).map_err(|error| error.to_string())?;
    diagnostics.extend(outcome.diagnostics);
    Ok(())
}

use judge::Crate;
use measure::Measured;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

const FILE: &str = "boundaries.toml";
/// Said with every report: what a reading of source text cannot find.
pub const UNSEEN: &str = "not seen: a method or field used on a value whose type is never \
    named; further uses of a name already imported (the `use` counts once); what a glob of \
    another module brings in; a path a macro builds from pieces, or that a macro from another \
    module expands; what another crate's macro or `include!` writes; a re-export hidden in a \
    `type` or `const`";

/// What one run found, for the report and for `--lower`.
pub struct Outcome {
    pub diagnostics: Vec<Value>,
    pub summaries: Vec<String>,
    /// References against the order: crate, from, to, count.
    pub against: BTreeMap<(String, String, String), usize>,
}

pub struct Member {
    pub name: String,
    pub directory: PathBuf,
}

/// The check over `members`. With `whole`, a table for a crate that is not
/// among them is refused too.
pub fn check(root: &Path, members: &[Member], whole: bool) -> Result<Outcome, String> {
    let mut outcome = Outcome {
        diagnostics: Vec::new(),
        summaries: Vec::new(),
        against: BTreeMap::new(),
    };
    let text = match fs::read_to_string(root.join(FILE)) {
        Ok(text) => text,
        // A generated calibration workspace has no list; the product does.
        Err(_) if members.iter().all(|m| m.name != "writfold-kb") => return Ok(outcome),
        Err(error) => return Err(format!("{FILE}: {error}")),
    };
    let plans = list::read(&text)?;
    let measured = measure_all(members)?;
    for (member, measured) in members.iter().zip(measured) {
        let Some(plan) = plans.get(&member.name) else {
            let what = format!(
                "{} has no [crate.{}] table: add one with its modules in `order`, lowest first",
                member.name, member.name
            );
            outcome.say("boundary-claim", FILE, 1, what);
            continue;
        };
        Crate {
            root,
            name: &member.name,
            plan,
            measured: &measured,
        }
        .judge(&mut outcome);
        for (path, line) in &measured.git {
            let path = path
                .strip_prefix(root)
                .unwrap_or(path)
                .display()
                .to_string();
            let what = "starts or looks for a `git`: every Git start goes through \
                        `writfold_runtime::git::start`, and one in a tool takes its \
                        claim (`unclaimed-effect`). This rule does not see a `git` named \
                        inside a macro's arguments, held in a variable or built from pieces, \
                        one a shell or another program starts, or what a dependency starts";
            outcome.say("git-start", &path, *line, what.to_owned());
        }
        for (path, line) in &measured.renames {
            let path = path.strip_prefix(root).unwrap_or(path);
            let what = "renames or links a file: a file is replaced through \
                        `writfold_runtime::fs::replace`; a move or a new name is listed \
                        with why in the xtask's `boundaries/renames.rs`";
            outcome.say(
                "file-replace",
                &path.display().to_string(),
                *line,
                what.to_owned(),
            );
        }
    }
    if whole {
        for (name, plan) in &plans {
            if members.iter().all(|m| &m.name != name) {
                let what = format!("[crate.{name}] names no workspace crate: remove the table");
                outcome.say("boundary-claim", FILE, plan.line, what);
            }
        }
    }
    Ok(outcome)
}

/// One thread for each crate: the largest one sets the time.
fn measure_all(members: &[Member]) -> Result<Vec<Measured>, String> {
    std::thread::scope(|scope| {
        let threads: Vec<_> = members
            .iter()
            .map(|member| scope.spawn(|| measure::measure(&member.directory)))
            .collect();
        threads
            .into_iter()
            .map(|thread| {
                thread
                    .join()
                    .map_err(|panic| format!("a measuring thread failed: {panic:?}"))?
            })
            .collect()
    })
}

impl Outcome {
    fn say(&mut self, rule: &str, path: &str, line: usize, message: String) {
        self.diagnostics
            .push(json!({"rule":rule,"path":path,"line":line,
            "message":message,"severity":"error"}));
    }
}
