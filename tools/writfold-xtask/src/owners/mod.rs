//! One owner per concept (#1695, docs/rfcs/2026-12-26-one-owner-per-concept.md):
//! `owners.toml` at the root, checked by `xtask owners` and `xtask quality`.
mod callers;
mod page;
mod parse;
mod scan;
#[cfg(test)]
mod tests;
mod toml;

use parse::{Concept, Second};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Write},
    path::Path,
};

pub const FILE: &str = "owners.toml";
const USAGE: &str = "usage: writfold-xtask owners [--root PATH] [--lower] [--page]";

pub struct Outcome {
    pub diagnostics: Vec<Value>,
    pub counts: BTreeMap<(String, String), usize>,
    pub concepts: Vec<Concept>,
    pub listed_seconds: usize,
    pub listed_against: usize,
}

impl Outcome {
    fn say(&mut self, rule: &str, path: &str, line: usize, message: String) {
        self.diagnostics.push(json!({
            "rule": rule,
            "severity": "error",
            "path": path,
            "line": line,
            "message": message,
        }));
    }
}

pub fn run(mut args: impl Iterator<Item = String>) -> Result<bool, String> {
    let mut root_arg = ".".to_owned();
    let mut lower = false;
    let mut write_page = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--lower" => lower = true,
            "--page" => write_page = true,
            "--root" => root_arg = args.next().ok_or(USAGE)?,
            _ => return Err(USAGE.into()),
        }
    }
    let root = fs::canonicalize(&root_arg).map_err(|e| format!("{root_arg}: {e}"))?;
    if lower {
        let initial = check(&root)?;
        let path = root.join(FILE);
        let text = fs::read_to_string(&path).map_err(|e| format!("{FILE}: {e}"))?;
        let (rewritten, changed) = parse::lowered(&text, &initial.counts);
        if changed > 0 {
            fs::write(&path, rewritten).map_err(|e| e.to_string())?;
        }
        writeln!(io::stdout(), "owners: {changed} rows lowered or removed")
            .map_err(|e| e.to_string())?;
    }
    let outcome = check(&root)?;
    if write_page {
        let rendered = page::render(&outcome.concepts);
        let dest = root.join(page::PAGE);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&dest, rendered).map_err(|e| e.to_string())?;
        writeln!(io::stdout(), "owners: wrote {}", page::PAGE).map_err(|e| e.to_string())?;
    }
    print(&outcome).map_err(|e| e.to_string())?;
    Ok(outcome.diagnostics.is_empty())
}

pub fn quality(root: &Path, diagnostics: &mut Vec<Value>) -> Result<(), String> {
    if !root.join(FILE).is_file() {
        return Ok(());
    }
    let mut outcome = check(root)?;
    let expected = page::render(&outcome.concepts);
    let page_path = root.join(page::PAGE);
    let current = fs::read_to_string(&page_path).unwrap_or_default();
    if current != expected {
        outcome.say(
            "owners-page",
            page::PAGE,
            1,
            "docs/writfold/owners.md is stale: run `cargo run -q -p writfold-xtask -- owners --page`"
                .into(),
        );
    }
    print(&outcome).map_err(|e| e.to_string())?;
    diagnostics.extend(outcome.diagnostics);
    Ok(())
}

pub fn print(outcome: &Outcome) -> io::Result<()> {
    let mut err = io::stderr().lock();
    for d in &outcome.diagnostics {
        let path = d["path"].as_str().unwrap_or("");
        let line = d["line"].as_u64().unwrap_or(1);
        let rule = d["rule"].as_str().unwrap_or("");
        let msg = d["message"].as_str().unwrap_or("");
        writeln!(err, "{path}:{line}: [{rule}] {msg}")?;
    }
    let mut out = io::stdout().lock();
    if outcome.diagnostics.is_empty() {
        writeln!(
            out,
            "OWNERS ok: {} concepts ({} second, {} against)",
            outcome.concepts.len(),
            outcome.listed_seconds,
            outcome.listed_against
        )?;
    } else {
        writeln!(
            out,
            "OWNERS failed: {} finding(s) ({} second, {} against)",
            outcome.diagnostics.len(),
            outcome.listed_seconds,
            outcome.listed_against
        )?;
    }
    Ok(())
}

pub fn check(root: &Path) -> Result<Outcome, String> {
    let text = fs::read_to_string(root.join(FILE)).map_err(|e| format!("{FILE}: {e}"))?;
    let concepts = parse::read(&text)?;
    let corpus = scan::Corpus::load(root)?;
    let mut outcome = Outcome {
        diagnostics: Vec::new(),
        counts: BTreeMap::new(),
        concepts: concepts.clone(),
        listed_seconds: concepts.iter().map(|c| c.second.len()).sum(),
        listed_against: concepts.iter().map(|c| c.against.len()).sum(),
    };
    for concept in &concepts {
        judge_concept(root, &corpus, concept, &mut outcome);
    }
    Ok(outcome)
}

fn owned_path(path: &str, allowed: &str) -> bool {
    path == allowed || path.starts_with(&format!("{allowed}/"))
}

fn judge_concept(root: &Path, corpus: &scan::Corpus, concept: &Concept, outcome: &mut Outcome) {
    for sec in &concept.second {
        if let Second::Held { held_by, line, .. } = sec
            && !root.join(held_by).exists()
        {
            outcome.say(
                "owners-second",
                FILE,
                *line,
                format!(
                    "concept `{}`: second `held_by` file `{held_by}` does not exist",
                    concept.name
                ),
            );
        }
    }
    let hits = scan::find_marks(corpus, concept);
    let mut per_file: BTreeMap<String, Vec<(usize, String)>> = BTreeMap::new();
    for hit in hits {
        if owned_path(&hit.path, &concept.owner)
            || concept
                .second
                .iter()
                .any(|s| owned_path(&hit.path, s.module()))
        {
            continue;
        }
        per_file
            .entry(hit.path)
            .or_default()
            .push((hit.line, hit.detail));
    }
    let against_map: BTreeMap<&str, usize> = concept
        .against
        .iter()
        .map(|a| (a.module.as_str(), a.sites))
        .collect();
    for (path, sites) in per_file {
        outcome
            .counts
            .insert((concept.name.clone(), path.clone()), sites.len());
        let allowed = against_map.get(path.as_str()).copied().unwrap_or(0);
        if sites.len() > allowed {
            let (line, detail) = &sites[0];
            let rule = if concept.name == "read-a-file" {
                "plain-read"
            } else {
                "owners-mark"
            };
            outcome.say(
                rule,
                &path,
                *line,
                format!(
                    "concept `{}` ({detail}) belongs to `{}`; found {} site(s) (allowed {allowed})",
                    concept.name,
                    concept.owner,
                    sites.len()
                ),
            );
        }
    }
    judge_callers(corpus, concept, outcome);
}

fn judge_callers(corpus: &scan::Corpus, concept: &Concept, outcome: &mut Outcome) {
    if concept.parts.is_empty() && concept.callers.is_empty() {
        return;
    }
    let parts: BTreeSet<&str> = concept.parts.iter().map(String::as_str).collect();
    let mut owned_parts: BTreeMap<&str, &str> = BTreeMap::new();
    let mut listed: BTreeSet<&str> = BTreeSet::new();
    for caller in &concept.callers {
        listed.insert(caller.module.as_str());
        for part in &caller.own {
            if !parts.contains(part.as_str()) {
                outcome.say(
                    "owners-caller-part",
                    FILE,
                    caller.line,
                    format!(
                        "concept `{}` caller `{}` owns unknown part {:?} (must match `parts` verbatim)",
                        concept.name, caller.module, part
                    ),
                );
            } else if let Some(first) = owned_parts.insert(part.as_str(), caller.module.as_str()) {
                outcome.say(
                    "owners-caller-overlap",
                    FILE,
                    caller.line,
                    format!(
                        "concept `{}` caller `{}` owns part {:?} already owned by `{first}`",
                        concept.name, caller.module, part
                    ),
                );
            }
        }
    }
    for (module, (file, line)) in callers::find_callers(corpus, &concept.owner) {
        if !listed.contains(module.as_str()) {
            outcome.say(
                "owners-caller",
                &file,
                line,
                format!(
                    "module `{module}` references `{}` (owner of `{}`) but is not listed in `callers`",
                    concept.owner, concept.name
                ),
            );
        }
    }
}
