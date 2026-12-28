//! Every core mutant in `laws/core_mutants.py` must live inside `CORE_MUTANTS`
//! so the proofs gate runs it, and `proofs/Calibrate.lean` must list the
//! calibrated claims (#1378, #1898).
use serde_json::{Value, json};
use std::{fs, path::Path};

const CORE: &str = "laws/core_mutants.py";
const CALIBRATE: &str = "proofs/Calibrate.lean";

/// An entry of a mutant file.
struct Entry {
    name: String,
    /// Line in the file, from 1.
    line: usize,
    /// Inside the list the stage reads.
    listed: bool,
}

/// Every finding under `root`. A tree without proofs, as the calibration
/// fixtures are, has none; a tree with either file must have both.
pub fn check(root: &Path, diagnostics: &mut Vec<Value>) -> Result<(), String> {
    let files = [CORE, CALIBRATE];
    if !files.iter().any(|file| root.join(file).exists()) {
        return Ok(());
    }
    let read = |file: &str| {
        fs::read_to_string(root.join(file)).map_err(|error| format!("{file}: {error}"))
    };
    let core = entries(&read(CORE)?, "CoreMutant", "CORE_MUTANTS = (");
    let calibrate = read(CALIBRATE)?;
    // A reader that finds nothing would pass everything.
    if core.is_empty() || !calibrate.contains("runWritfoldCalibration") {
        return Err(format!(
            "no mutant or calibration read from {CORE} or {CALIBRATE}"
        ));
    }
    diagnostics.extend(findings(&core));
    Ok(())
}

fn findings(core: &[Entry]) -> Vec<Value> {
    let mut out = Vec::new();
    for entry in core.iter().filter(|entry| !entry.listed) {
        let name = &entry.name;
        out.push(json!({
            "rule": "mutant-never-run",
            "path": CORE,
            "line": entry.line,
            "message": format!("the mutant {name} is outside CORE_MUTANTS, so no stage runs it"),
            "severity": "error"
        }));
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

#[cfg(test)]
mod tests;
