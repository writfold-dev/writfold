//! The records `kb policy --use` counts (RFC 2026-12-19-wired-and-used,
//! #727): the session ledgers and the guard log of this clone, and the run
//! records of the KB (receipts, statements, invocations, delivery
//! candidates). Reads only: no transcript of any host, no clock, nothing
//! outside the KB and its Git directory, and nothing is written. A source
//! that was not read whole says so, so a caller never claims "none" from
//! it ([`writfold_core::account::search`]).
use crate::workspace::Workspace;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The kind words of a counted definition, as the table prints them.
pub type Key = (&'static str, String);

/// What the records say of one definition.
#[derive(Clone, Debug, Default)]
pub struct Tally {
    pub count: usize,
    pub first: Option<String>,
    pub last: Option<String>,
    /// Sessions (ledgers, the log) or runs it was seen in.
    pub within: BTreeSet<String>,
    pub sources: BTreeSet<&'static str>,
}

/// One record source: how much it holds and whether it was read whole.
#[derive(Clone, Debug, Default)]
pub struct Source {
    pub name: &'static str,
    pub units: usize,
    pub first: Option<String>,
    pub last: Option<String>,
    pub whole: bool,
    /// Why it was not whole.
    pub why: String,
}

impl Source {
    fn new(name: &'static str) -> Source {
        Source {
            name,
            whole: true,
            ..Source::default()
        }
    }

    fn stamp(&mut self, at: &str) {
        if at.is_empty() {
            return;
        }
        if self.first.as_deref().is_none_or(|f| at < f) {
            self.first = Some(at.to_owned());
        }
        if self.last.as_deref().is_none_or(|l| at > l) {
            self.last = Some(at.to_owned());
        }
    }

    fn partial(&mut self, why: String) {
        if self.whole {
            self.whole = false;
            self.why = why;
        }
    }
}

/// Every record read.
#[derive(Clone, Debug)]
pub struct Records {
    pub tallies: BTreeMap<Key, Tally>,
    pub ledgers: Source,
    pub log: Source,
    pub runs: Source,
}

impl Records {
    fn new() -> Records {
        Records {
            tallies: BTreeMap::new(),
            ledgers: Source::new("session ledgers"),
            log: Source::new("guard log"),
            runs: Source::new("runs"),
        }
    }

    /// One more record of `kind` `id`, from `source`, in `within`.
    fn add(&mut self, key: Key, source: &'static str, (within, at): (&str, &str)) {
        let t = self.tallies.entry(key).or_default();
        t.count += 1;
        t.sources.insert(source);
        if !within.is_empty() {
            t.within.insert(within.to_owned());
        }
        if !at.is_empty() {
            if t.first.as_deref().is_none_or(|f| at < f) {
                t.first = Some(at.to_owned());
            }
            if t.last.as_deref().is_none_or(|l| at > l) {
                t.last = Some(at.to_owned());
            }
        }
    }
}

/// The instruction files of declared skills, as a ledger's read names
/// them (a path relative to its repository), with the skill's id.
pub type Instructions = Vec<(String, String)>;

/// Read every source.
pub fn read(ws: &Workspace, instructions: &Instructions) -> Records {
    let mut out = Records::new();
    if let Some(repo) = &ws.repo {
        let base = repo.git_dir.join("writfold");
        ledgers(
            &mut out,
            &base.join(crate::guard::ledger::DIR),
            instructions,
        );
        log(&mut out, &base.join(crate::guard::log::FILE));
    }
    runs(&mut out, &ws.root.join("runs"));
    out
}

fn files(dir: &Path, ext: &str) -> Result<Vec<std::path::PathBuf>, String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    };
    let mut out: Vec<std::path::PathBuf> = entries
        .filter_map(std::result::Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == ext))
        .collect();
    out.sort();
    Ok(out)
}

fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or("").to_owned()
}

fn ledgers(out: &mut Records, dir: &Path, skills: &Instructions) {
    let found = match files(dir, "jsonl") {
        Ok(found) => found,
        Err(why) => return out.ledgers.partial(why),
    };
    for path in found {
        let session = path
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        out.ledgers.units += 1;
        let read = crate::guard::ledger::read(&path);
        if let crate::guard::ledger::State::Partial(why)
        | crate::guard::ledger::State::Unreadable(why) = &read.state
        {
            out.ledgers.partial(format!("ledger {session}: {why}"));
        }
        let Ok(raw) = crate::files::text(&path) else {
            continue;
        };
        for line in raw
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        {
            ledger_line(out, &session, &line, skills);
        }
    }
}

fn ledger_line(out: &mut Records, session: &str, v: &Value, skills: &Instructions) {
    if v["schema"] != crate::guard::ledger::SCHEMA || v["event"] != "post-tool" {
        return;
    }
    let at = text(v, "at");
    out.ledgers.stamp(&at);
    let (kind, subject, tool) = (text(v, "kind"), text(v, "subject"), text(v, "tool"));
    let seen = (session, at.as_str());
    match kind.as_str() {
        "skill" => out.add(("skill", subject.clone()), "ledger", seen),
        "spawn" => out.add(("agent", subject.clone()), "ledger", seen),
        "tool" => out.add(("tool", subject.clone()), "ledger", seen),
        "file.read" if whole_read(v) => {
            let path = text(v, "path");
            for (_, id) in skills.iter().filter(|(p, _)| *p == path) {
                out.add(("skill", id.clone()), "ledger", seen);
            }
        }
        _ => {}
    }
    if kind != "tool" && !tool.is_empty() {
        out.add(("tool", tool), "ledger", seen);
    }
}

/// A read that returned its whole file, or whose harness did not say.
fn whole_read(v: &Value) -> bool {
    let lines = &v["lines"];
    match lines.is_object() {
        false => true,
        true => lines["first"] == 1 && lines["returned"] == lines["total"],
    }
}

fn log(out: &mut Records, file: &Path) {
    let (entries, unparsed) = crate::guard::log::read(file);
    if unparsed > 0 {
        let why = format!("{unparsed} lines did not parse");
        out.log.partial(why);
    }
    out.log.units = entries.len();
    for e in &entries {
        let at = text(e, "at");
        out.log.stamp(&at);
        if let Some(rule) = e["rule"].as_str() {
            out.add(
                ("rule", rule.to_owned()),
                "guard log",
                (&text(e, "session"), &at),
            );
        }
    }
}

/// The JSON of every `*.json` file in `dir`; a file that does not parse
/// makes the source partial.
fn jsons(out: &mut Records, dir: &Path) -> Vec<(String, Value)> {
    let found = match files(dir, "json") {
        Ok(found) => found,
        Err(why) => {
            out.runs.partial(why);
            return Vec::new();
        }
    };
    let mut all = Vec::new();
    for path in found {
        let parsed = crate::files::text(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok());
        match parsed {
            Some(v) => all.push((path.display().to_string(), v)),
            None => out
                .runs
                .partial(format!("{} did not parse", path.display())),
        }
    }
    all
}

fn subdirs(out: &mut Records, dir: &Path) -> Vec<std::path::PathBuf> {
    match std::fs::read_dir(dir) {
        Ok(entries) => {
            let mut v: Vec<_> = entries
                .filter_map(std::result::Result::ok)
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            v.sort();
            v
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => {
            out.runs.partial(format!("{}: {e}", dir.display()));
            Vec::new()
        }
    }
}

fn runs(out: &mut Records, dir: &Path) {
    let mut run_dirs = Vec::new();
    for entry in subdirs(out, dir) {
        let name = entry
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        if crate::layout::is_month(&name) && !entry.join("manifest.json").is_file() {
            run_dirs.extend(subdirs(out, &entry));
        } else {
            run_dirs.push(entry);
        }
    }
    for run in run_dirs {
        let id = run
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        out.runs.units += 1;
        for (_, v) in jsons(out, &run.join(crate::gate::receipt::DIR)) {
            run_record(out, &id, &v, "gate", "gate");
        }
        for (_, v) in jsons(out, &run.join("statements")) {
            run_record(out, &id, &v, "obligation", "gate");
        }
        for (_, v) in jsons(out, &run.join(crate::agents::invocation::DIR)) {
            invocation(out, &id, &v);
        }
        for cand in subdirs(out, &run.join(crate::deliver::candidate::DIR)) {
            let manifest = cand.join(crate::deliver::candidate::MANIFEST);
            let parsed = crate::files::text(&manifest)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok());
            match parsed {
                Some(v) => run_record(out, &id, &v, "mode", "mode"),
                None => out
                    .runs
                    .partial(format!("{} did not parse", manifest.display())),
            }
        }
    }
}

/// A record naming one definition by `field`.
fn run_record(out: &mut Records, run: &str, v: &Value, field: &str, kind: &'static str) {
    let at = text(v, "recorded");
    out.runs.stamp(&at);
    if let Some(id) = v[field].as_str() {
        out.add((kind, id.to_owned()), "runs", (run, &at));
    }
}

/// An invocation names its agent and every definition of its closure.
fn invocation(out: &mut Records, run: &str, v: &Value) {
    let at = text(v, "recorded");
    out.runs.stamp(&at);
    let seen = (run, at.as_str());
    if let Some(agent) = v["agent"].as_str() {
        out.add(("agent", agent.to_owned()), "runs", seen);
    }
    for d in v["definitions"].as_array().into_iter().flatten() {
        let kind = match d["kind"].as_str() {
            Some("skill") => "skill",
            Some("tool") => "tool",
            _ => continue,
        };
        out.add((kind, text(d, "id")), "runs", seen);
    }
}
