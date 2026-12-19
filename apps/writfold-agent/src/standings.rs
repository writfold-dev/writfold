//! The standing of each effect for a session (#550): the defaults, the
//! operator's own `~/.config/writfold/harness.toml`, and the project's
//! `.writfold/harness.toml`, which is under the policy pin.
//!
//! The project's file can only narrow: it may set an effect to `ask` or
//! `off`, and a file that says `held` is refused at session start, naming
//! its line. The effective standing is the stricter of the two, by Core's
//! proved `approval::effective`. The operator's file may hold the network
//! or publishing; neither file can hold `outside`.
use crate::roots::{Declared, parse};
use std::path::{Path, PathBuf};
use writfold_core::native::approval::{Standing, effective, project_ok};
use writfold_harness::standings::Standings;

/// The effects a file may name.
const EFFECTS: [&str; 6] = ["read", "change", "network", "folders", "deliver", "publish"];

fn standing_of(word: &str) -> Standing {
    match word {
        "held" => Standing::Held,
        "off" => Standing::Off,
        _ => Standing::Ask,
    }
}

/// The defaults: reading and changes inside the sandbox are held; the
/// network, folders outside the tree, delivery and publishing ask; `outside`
/// asks and is never held.
pub fn defaults() -> Standings {
    Standings {
        change: Standing::Held,
        network: Standing::Ask,
        folders: Standing::Ask,
        deliver: Standing::Ask,
        publish: Standing::Ask,
        outside: Standing::Ask,
        never_outside: Vec::new(),
        confirm: false,
        ask_wait_s: None,
    }
}

fn slot<'a>(standings: &'a mut Standings, name: &str) -> Option<&'a mut Standing> {
    match name {
        "change" => Some(&mut standings.change),
        "network" => Some(&mut standings.network),
        "folders" => Some(&mut standings.folders),
        "deliver" => Some(&mut standings.deliver),
        "publish" => Some(&mut standings.publish),
        "outside" => Some(&mut standings.outside),
        _ => None,
    }
}

fn read(file: &Path) -> Result<Option<Declared>, String> {
    match std::fs::read_to_string(file) {
        Ok(text) => parse(&text)
            .map(Some)
            .map_err(|why| format!("{}: {why}", file.display())),
        Err(_) => Ok(None),
    }
}

/// Apply one file's `[effects]`. `own` is the operator's file.
fn apply(
    standings: &mut Standings,
    declared: &Declared,
    (file, own): (&Path, bool),
) -> Result<(), String> {
    if let Some((wait, line)) = declared.ask_wait {
        let problem = |why: &str| format!("{}: line {line}: {why}", file.display());
        if wait == 0 {
            return Err(problem(
                "`wait_s` is a number of seconds, at least 1; leave it out to wait",
            ));
        }
        // A project's wait can only be shorter than the operator's: a
        // request ends sooner, never later.
        standings.ask_wait_s = match (own, standings.ask_wait_s) {
            (false, Some(held)) => Some(held.min(wait)),
            _ => Some(wait),
        };
    }
    for (name, word, line) in &declared.effects {
        let said = standing_of(word);
        let problem = |why: &str| format!("{}: line {line}: {why}", file.display());
        if name != "outside" && !EFFECTS.contains(&name.as_str()) {
            return Err(problem(&format!("`{name}` is not an effect")));
        }
        if name == "read" {
            return Err(problem(
                "reading is always held; there is nothing to narrow",
            ));
        }
        if name == "outside" && said == Standing::Held {
            return Err(problem("`outside` is never held, in any file"));
        }
        if !own && !project_ok(said) {
            return Err(problem(&format!(
                "a project file can only narrow: `{name} = \"held\"` is refused (only the operator's own file may hold an effect)"
            )));
        }
        let Some(current) = slot(standings, name) else {
            continue;
        };
        *current = if own {
            // The operator's file replaces the default; a later project
            // file narrows it.
            said
        } else {
            effective(said, *current)
        };
    }
    Ok(())
}

/// The session's standings. An error names the file and the line, and the
/// session does not start.
pub fn for_session(files: &[PathBuf], home: Option<&Path>) -> Result<Standings, String> {
    let mut standings = defaults();
    if let Some(home) = home {
        let mine = home.join(".config/writfold/harness.toml");
        if let Some(declared) = read(&mine)? {
            apply(&mut standings, &declared, (&mine, true))?;
        }
    }
    for file in files {
        if let Some(declared) = read(file)? {
            apply(&mut standings, &declared, (file, false))?;
            standings.never_outside.extend(
                declared
                    .never
                    .iter()
                    .map(|command| command.split_whitespace().map(str::to_owned).collect()),
            );
        }
    }
    Ok(standings)
}

#[cfg(test)]
mod tests;
