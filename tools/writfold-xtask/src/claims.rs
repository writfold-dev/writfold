//! A mutant that no stage runs is no evidence, and nothing else says so
//! (#1378). The claims stage runs the kernel mutants the claims of
//! `proofs/claims.toml` name, and the core mutants stage runs the entries of
//! `CORE_MUTANTS`. This refuses a kernel mutant no claim names, and a mutant
//! written outside the list its stage reads.
//!
//! Both Python files are read as text: an entry is `Mutant("name"` or
//! `CoreMutant("name"` in code. That `claims.toml` declares each kernel
//! mutant as `proofs/mutants.py` has it is `scripts/claims_mutants.py`'s
//! check.
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::Path};

/// The kernel mutants that are outside the claims on purpose, each with its
/// reason. This is the one place for an exception.
const EXEMPT: &[(&str, &str)] = &[];

const KERNEL: &str = "proofs/mutants.py";
const CORE: &str = "laws/core_mutants.py";
const CLAIMS: &str = "proofs/claims.toml";

/// An entry of a mutant file.
struct Entry {
    name: String,
    /// Line in the file, from 1.
    line: usize,
    /// Inside the list the stage reads.
    listed: bool,
}

/// Every finding under `root`. A tree without proofs, as the calibration
/// fixtures are, has none; a tree with some of the three files must have all.
pub fn check(root: &Path, diagnostics: &mut Vec<Value>) -> Result<(), String> {
    let files = [KERNEL, CORE, CLAIMS];
    if !files.iter().any(|file| root.join(file).exists()) {
        return Ok(());
    }
    let read = |file: &str| {
        fs::read_to_string(root.join(file)).map_err(|error| format!("{file}: {error}"))
    };
    let kernel = entries(&read(KERNEL)?, "Mutant", "MUTANTS = (");
    let core = entries(&read(CORE)?, "CoreMutant", "CORE_MUTANTS = (");
    let claimed = claimed(&read(CLAIMS)?)?;
    // A reader that finds nothing would pass everything.
    if kernel.is_empty() || core.is_empty() || claimed.is_empty() {
        return Err(format!("no mutant read from {KERNEL}, {CORE} or {CLAIMS}"));
    }
    diagnostics.extend(findings(&kernel, &core, &claimed, EXEMPT));
    Ok(())
}

fn findings(
    kernel: &[Entry],
    core: &[Entry],
    claimed: &BTreeSet<String>,
    exempt: &[(&str, &str)],
) -> Vec<Value> {
    let mut out = Vec::new();
    let mut say = |path: &str, line: usize, message: String| {
        out.push(
            json!({"rule": "mutant-never-run", "path": path, "line": line,
            "message": message, "severity": "error"}),
        );
    };
    for (path, list, entries) in [(KERNEL, "MUTANTS", kernel), (CORE, "CORE_MUTANTS", core)] {
        for entry in entries.iter().filter(|entry| !entry.listed) {
            let name = &entry.name;
            say(
                path,
                entry.line,
                format!("the mutant {name} is outside {list}, so no stage runs it"),
            );
        }
    }
    let excused = |name: &str| exempt.iter().any(|(exempt, _)| *exempt == name);
    for entry in kernel.iter().filter(|entry| entry.listed) {
        let name = &entry.name;
        if !claimed.contains(name) && !excused(name) {
            let message = format!(
                "no claim of {CLAIMS} names the mutant {name}, so no release runs it: name it in \
                 the `mutants` of the claim of the function it changes, or list it with a reason \
                 in EXEMPT (tools/writfold-xtask/src/claims.rs)"
            );
            say(KERNEL, entry.line, message);
        }
    }
    for (name, _) in exempt {
        let there = kernel.iter().any(|entry| entry.name == *name);
        if !there || claimed.contains(*name) {
            let message = format!("EXEMPT lists {name}, which is claimed or is no mutant");
            say(KERNEL, 1, message);
        }
    }
    out
}

/// The entries `call("name"` of `text`, and whether each is in the list that
/// opens with the line `opens` and closes with a line `)`. A match after a
/// quote or a `#` is text about a mutant, not one.
fn entries(text: &str, call: &str, opens: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut listed = false;
    let open = format!("{call}(");
    for (index, line) in text.lines().enumerate() {
        match () {
            () if line == opens => listed = true,
            () if line == ")" => listed = false,
            () => {}
        }
        let mut parts = line.split(open.as_str());
        let mut before = parts.next().unwrap_or_default().to_owned();
        for after in parts {
            let in_code = !before.contains(['"', '\'', '#'])
                && !before.ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
            let mut chars = after.chars();
            let quote = chars.next().filter(|c| matches!(c, '"' | '\''));
            let name = quote.and_then(|quote| chars.as_str().split(quote).next());
            if let Some(name) = name.filter(|_| in_code) {
                out.push(Entry {
                    name: name.to_owned(),
                    line: index + 1,
                    listed,
                });
            }
            before.push_str(&open);
            before.push_str(after);
        }
    }
    out
}

/// The names in the `mutants` arrays of the `[[claim]]` tables.
fn claimed(text: &str) -> Result<BTreeSet<String>, String> {
    let mut names = BTreeSet::new();
    let (mut claim, mut open) = (false, false);
    for (index, raw) in text.lines().enumerate() {
        let line = bare(raw);
        let value = if open {
            line
        } else if line.starts_with('[') {
            claim = line == "[[claim]]";
            continue;
        } else {
            match line.split_once('=') {
                Some((key, value)) if claim && key.trim() == "mutants" => value.trim(),
                Some(_) | None => continue,
            }
        };
        if !open && !value.starts_with('[') {
            let at = index + 1;
            return Err(format!("{CLAIMS}:{at}: `mutants` must be an array"));
        }
        open = !value.ends_with(']');
        names.extend(value.split('"').skip(1).step_by(2).map(str::to_owned));
    }
    Ok(names)
}

/// The line without its comment and outer space.
fn bare(line: &str) -> &str {
    let mut quoted = false;
    let end = line.char_indices().find(|&(_, c)| {
        quoted ^= c == '"';
        c == '#' && !quoted
    });
    line.get(..end.map_or(line.len(), |(index, _)| index))
        .unwrap_or(line)
        .trim()
}

#[cfg(test)]
mod tests;
