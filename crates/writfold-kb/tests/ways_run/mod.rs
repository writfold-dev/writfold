//! Shared steps for the ways-past-a-guard run tests: snapshot a KB, find
//! the files a command changed, and match them against a table row's
//! `record` pattern.
#![allow(
    dead_code,
    reason = "shared by several test binaries; each one uses only part of it"
)]
use crate::support::{TestResult, World};
use std::collections::BTreeMap;
use std::path::Path;
use writfold_kb::guard::ways::{TABLE, Way};

/// Every file of the KB, root-relative, with its bytes: the working tree
/// and the local state under `.git/writfold`, nothing else of `.git`.
pub type Snapshot = BTreeMap<String, Vec<u8>>;

fn walk(root: &Path, dir: &Path, out: &mut Snapshot) -> TestResult {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let rel = path.strip_prefix(root)?.to_string_lossy().into_owned();
        if rel == ".git" {
            if path.join("writfold").exists() {
                walk(root, &path.join("writfold"), out)?;
            }
        } else if path.is_dir() {
            walk(root, &path, out)?;
        } else {
            out.insert(rel, std::fs::read(&path)?);
        }
    }
    Ok(())
}

pub fn snapshot(w: &World) -> TestResult<Snapshot> {
    let mut out = Snapshot::new();
    walk(&w.kb, &w.kb, &mut out)?;
    Ok(out)
}

/// The paths that are new or hold other bytes than before.
pub fn changed(before: &Snapshot, after: &Snapshot) -> Vec<String> {
    after
        .iter()
        .filter(|(path, bytes)| before.get(*path) != Some(*bytes))
        .map(|(path, _)| path.clone())
        .collect()
}

/// A `record` pattern as a regex: `<...>` and `*` stand for part of one
/// path segment, and `<git dir>` is `.git`.
pub fn pattern(record: &str) -> TestResult<regex::Regex> {
    let record = record.replace("<git dir>", ".git");
    let mut out = String::from("^");
    let mut chars = record.chars();
    while let Some(c) = chars.next() {
        match c {
            '<' => {
                let mut name = String::new();
                for d in chars.by_ref() {
                    if d == '>' {
                        break;
                    }
                    name.push(d);
                }
                if name == "run" {
                    out.push_str("(?:[0-9]{4}-[0-9]{2}/)?[^/]+");
                } else {
                    out.push_str("[^/]+");
                }
            }
            '*' => out.push_str("[^/]*"),
            c => out.push_str(&regex::escape(&c.to_string())),
        }
    }
    out.push('$');
    Ok(regex::Regex::new(&out)?)
}

/// The row whose command is exactly `command`.
pub fn row(command: &str) -> TestResult<&'static Way> {
    TABLE
        .iter()
        .find(|w| w.command == command)
        .ok_or_else(|| format!("no row for {command}").into())
}

/// The paths the command changed that the row's `record` pattern names;
/// an error when there are none.
pub fn leaves(command: &str, before: &Snapshot, after: &Snapshot) -> TestResult<Vec<String>> {
    let w = row(command)?;
    let re = pattern(w.record)?;
    let all = changed(before, after);
    let hit: Vec<String> = all.iter().filter(|p| re.is_match(p)).cloned().collect();
    if hit.is_empty() {
        return Err(format!("{command}: record {} matches none of {all:?}", w.record).into());
    }
    Ok(hit)
}
