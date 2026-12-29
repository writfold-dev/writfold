//! Verify that every proved kernel linked in `laws/laws.toml` is reached by
//! non-test workspace code unless its row explicitly declares `runs = false`
//! with an issue, and that no `runs = false` row is actually reached (#1692,
//! RFC `2026-12-26-one-owner-per-concept.md`).
mod links;
mod mark;
#[cfg(test)]
mod tests;

use links::Link;
use mark::{FnSpan, enclosing};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};

const LAWS: &str = "laws/laws.toml";

/// Findings from comparing `laws/laws.toml` against what the compiler reached.
#[derive(Debug, Default, Eq, PartialEq)]
pub struct Verdict {
    /// Linked without `runs = false`, yet nothing outside test code reaches it.
    pub unreached: Vec<Link>,
    /// Marked `runs = false`, yet non-test code reaches it.
    pub reached_not_run: Vec<Link>,
    /// Linked function not found in `crates/writfold-core/src`.
    pub missing_source: Vec<String>,
    pub running: usize,
    pub not_run: usize,
}

impl Verdict {
    pub fn ok(&self) -> bool {
        self.unreached.is_empty()
            && self.reached_not_run.is_empty()
            && self.missing_source.is_empty()
    }
}

/// Pure judgment of `links` against the set of functions the compiler reached.
pub fn judge(links: &[Link], reached: &BTreeSet<String>, missing: BTreeSet<String>) -> Verdict {
    let mut verdict = Verdict {
        missing_source: missing.into_iter().collect(),
        ..Verdict::default()
    };
    for link in links {
        let is_reached = reached.contains(&link.function);
        if link.runs {
            if is_reached {
                verdict.running += 1;
            } else {
                verdict.unreached.push(link.clone());
            }
        } else if is_reached {
            verdict.reached_not_run.push(link.clone());
        } else {
            verdict.not_run += 1;
        }
    }
    verdict
}

/// CLI entrypoint for `writfold-xtask kernels [--root PATH]`.
pub fn run(mut args: impl Iterator<Item = String>) -> Result<bool, String> {
    let mut root = PathBuf::from(".");
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--root" => {
                let value = args.next().ok_or("--root requires a path")?;
                root = PathBuf::from(value);
            }
            other => return Err(format!("unknown kernels option `{other}`")),
        }
    }
    let root = root
        .canonicalize()
        .map_err(|e| format!("{}: {e}", root.display()))?;
    let verdict = check(&root)?;
    print(&verdict).map_err(|e| e.to_string())?;
    Ok(verdict.ok())
}

/// Run the compiler probe in a scratch copy under `target/xtask-kernels` and
/// compute transitive reachability from non-test workspace code outside
/// `writfold-core`.
pub fn check(root: &Path) -> Result<Verdict, String> {
    let links = links::load(&root.join(LAWS))?;
    let all: BTreeSet<String> = links.iter().map(|l| l.function.clone()).collect();
    let base = std::env::var_os("CARGO_TARGET_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target"));
    let scratch = base.join("xtask-kernels");
    let work = scratch.join("work");
    let target_dir = scratch.join("target");
    sync_workspace(root, &work)?;
    let marked = mark::mark_all(&work.join("crates/writfold-core/src"))?;
    let missing: BTreeSet<String> = all.difference(&marked.found).cloned().collect();
    let stdout = run_probe(&work, &target_dir)?;
    let reached = resolve_reachability(&stdout, &marked.spans);
    Ok(judge(&links, &reached, missing))
}

fn print(verdict: &Verdict) -> io::Result<()> {
    let mut err = io::stderr().lock();
    for path in &verdict.missing_source {
        writeln!(
            err,
            "{LAWS}: `{path}` was not found in crates/writfold-core/src"
        )?;
    }
    for link in &verdict.unreached {
        writeln!(
            err,
            "{LAWS}:{}: `{}` is linked to {} and nothing outside test code reaches it",
            link.line, link.function, link.theorem
        )?;
        writeln!(
            err,
            "  call it where the decision is taken, move its laws to the kernel that runs, or say `runs = false` with an issue in its row"
        )?;
    }
    for link in &verdict.reached_not_run {
        writeln!(
            err,
            "{LAWS}:{}: `{}` has `runs = false` but non-test code reaches it",
            link.line, link.function
        )?;
    }
    let mut out = io::stdout().lock();
    if verdict.ok() {
        writeln!(
            out,
            "KERNELS ok: {} run, {} listed with `runs = false`",
            verdict.running, verdict.not_run
        )
    } else {
        let bad =
            verdict.unreached.len() + verdict.reached_not_run.len() + verdict.missing_source.len();
        writeln!(
            err,
            "KERNELS failed: {bad} problem(s) ({} run, {} listed with `runs = false`)",
            verdict.running, verdict.not_run
        )
    }
}

fn run_probe(work: &Path, target_dir: &Path) -> Result<String, String> {
    let output = Command::new("cargo")
        .args([
            "check",
            "--workspace",
            "--locked",
            "--offline",
            "--message-format=json",
        ])
        .current_dir(work)
        .env("CARGO_TARGET_DIR", target_dir)
        .env("RUSTFLAGS", "--cap-lints warn")
        .output()
        .map_err(|e| format!("cargo check failed to start: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "cargo check failed in scratch workspace:\n{stderr}"
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Extract external call roots and intra-core call edges from `cargo check`
/// JSON output, then BFS from external roots.
fn resolve_reachability(stdout: &str, spans: &BTreeMap<String, Vec<FnSpan>>) -> BTreeSet<String> {
    let mut roots = BTreeSet::new();
    let mut edges: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for line in stdout.lines() {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if value["reason"].as_str() != Some("compiler-message") {
            continue;
        }
        let msg = &value["message"];
        if msg["code"]["code"].as_str() != Some("deprecated") {
            continue;
        }
        let Some(text) = msg["message"].as_str() else {
            continue;
        };
        let mut targets = BTreeSet::new();
        extract_probe_notes(text, &mut targets);
        if targets.is_empty() {
            continue;
        }
        let site = primary_span(msg);
        match site {
            Some((file, line_no)) if file.starts_with("crates/writfold-core/src/") => {
                if let Some(caller) = spans.get(&file).and_then(|list| enclosing(list, line_no)) {
                    edges.entry(caller.to_owned()).or_default().extend(targets);
                }
            }
            _ => roots.extend(targets),
        }
    }
    bfs(roots, &edges)
}

fn primary_span(msg: &Value) -> Option<(String, usize)> {
    let arr = msg["spans"].as_array()?;
    let span = arr
        .iter()
        .find(|s| s["is_primary"].as_bool() == Some(true))
        .or_else(|| arr.first())?;
    let file = span["file_name"].as_str()?.replace('\\', "/");
    let line = usize::try_from(span["line_start"].as_u64()?).ok()?;
    Some((file, line))
}

fn bfs(roots: BTreeSet<String>, edges: &BTreeMap<String, BTreeSet<String>>) -> BTreeSet<String> {
    let mut reached = roots.clone();
    let mut queue: VecDeque<String> = roots.into_iter().collect();
    while let Some(node) = queue.pop_front() {
        if let Some(nexts) = edges.get(&node) {
            for next in nexts {
                if reached.insert(next.clone()) {
                    queue.push_back(next.clone());
                }
            }
        }
    }
    reached
}

fn extract_probe_notes(text: &str, seen: &mut BTreeSet<String>) {
    let mut rest = text;
    while let Some(idx) = rest.find("probe:") {
        let after = &rest[idx + 6..];
        let end = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'))
            .unwrap_or(after.len());
        if end > 0 {
            seen.insert(after[..end].to_owned());
        }
        rest = &after[end..];
    }
}

fn sync_workspace(root: &Path, work: &Path) -> Result<(), String> {
    if work.exists() {
        fs::remove_dir_all(work).map_err(|e| format!("{}: {e}", work.display()))?;
    }
    fs::create_dir_all(work).map_err(|e| format!("{}: {e}", work.display()))?;
    for entry in fs::read_dir(root).map_err(|e| format!("{}: {e}", root.display()))? {
        let entry = entry.map_err(|e| format!("{}: {e}", root.display()))?;
        let name = entry.file_name();
        if name == "target" || name == ".git" || name == "crates" {
            continue;
        }
        link_or_copy(&entry.path(), &work.join(&name))?;
    }
    let work_crates = work.join("crates");
    fs::create_dir_all(&work_crates).map_err(|e| format!("{}: {e}", work_crates.display()))?;
    for entry in fs::read_dir(root.join("crates")).map_err(|e| format!("crates: {e}"))? {
        let entry = entry.map_err(|e| format!("crates: {e}"))?;
        let name = entry.file_name();
        if name == "writfold-core" {
            copy_dir(&entry.path(), &work_crates.join(&name))?;
        } else {
            link_or_copy(&entry.path(), &work_crates.join(&name))?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn link_or_copy(src: &Path, dst: &Path) -> Result<(), String> {
    std::os::unix::fs::symlink(src, dst)
        .map_err(|e| format!("symlink {} -> {}: {e}", dst.display(), src.display()))
}

#[cfg(not(unix))]
fn link_or_copy(src: &Path, dst: &Path) -> Result<(), String> {
    if src.is_dir() {
        copy_dir(src, dst)
    } else {
        fs::copy(src, dst)
            .map(|_| ())
            .map_err(|e| format!("{}: {e}", src.display()))
    }
}

fn copy_dir(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("{}: {e}", dst.display()))?;
    for entry in fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))? {
        let entry = entry.map_err(|e| format!("{}: {e}", src.display()))?;
        let path = entry.path();
        let target = dst.join(entry.file_name());
        let ty = entry
            .file_type()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if ty.is_dir() {
            copy_dir(&path, &target)?;
        } else if ty.is_file() {
            fs::copy(&path, &target).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    Ok(())
}
