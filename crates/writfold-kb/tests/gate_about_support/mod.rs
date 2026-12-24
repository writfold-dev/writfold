//! Shared by the `gate_about*` tests.
#![allow(dead_code, reason = "shared by two test targets; each uses a part")]
use super::support::{NOW, TestResult, World};
use std::path::PathBuf;
use writfold_kb::Verb;
use writfold_kb::gate::statement::Kind;
use writfold_kb::gate::{GateVerb, Say};

pub const RUN: &str = "run-20261101T090000Z-a1b2c3";

/// Passes unless the value of `pr` or the brief says `bad`; every argument
/// goes to `{artifacts}/argv`, one per NUL.
pub const REVIEW: &str = r#"printf '%s\0' "$@" > "$WRITFOLD_GATE_ARTIFACTS/argv"; ! grep -q bad "$2" && case "$1" in *bad*) exit 1;; esac"#;

pub fn define(w: &World, id: &str, extra: &str, argv: &[&str]) -> TestResult {
    let gates = w.kb.join(".writfold/gates");
    std::fs::create_dir_all(&gates)?;
    let text = format!(
        "schema = \"writfold-gate/1\"\nid = \"{id}\"\nversion = 1\nclass = \"observed\"\n{extra}argv = {}\ntimeout_seconds = 60\nscope = [\"src/ledger.rs\"]\n",
        serde_json::to_string(argv)?
    );
    std::fs::write(gates.join(format!("{id}.toml")), text)?;
    Ok(())
}

pub fn review(w: &World, extra: &str) -> TestResult {
    define(
        w,
        "review",
        &format!("about = [\"pr\"]\nabout_files = [\"brief\"]\n{extra}"),
        &["sh", "-c", REVIEW, "sh", "{about.pr}", "{about.brief}"],
    )
}

pub fn call(w: &World, verb: Verb, at: i64) -> TestResult<(String, u8)> {
    let mut request = w.request(verb);
    request.now = Some(NOW + at);
    request.cwd = w.base.clone();
    w.run(&request)
}

/// The answer, or the refusal as text.
pub fn said(result: TestResult<(String, u8)>) -> String {
    match result {
        Ok((text, exit)) => format!("exit {exit}: {text}"),
        Err(e) => e.to_string(),
    }
}

pub fn flags(about: &[&str]) -> Vec<String> {
    about.iter().map(|a| (*a).to_owned()).collect()
}

pub fn run_gate(w: &World, id: &str, about: &[&str], at: i64) -> TestResult<(String, u8)> {
    let verb = GateVerb::Run {
        id: id.into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        record: None,
        base: None,
        about: flags(about),
    };
    call(w, Verb::Gate(verb), at)
}

pub fn run(w: &World, pr: &str, brief: &str, at: i64) -> TestResult<(String, u8)> {
    let (pr, brief) = (format!("pr={pr}"), format!("brief={brief}"));
    run_gate(w, "review", &[&pr, &brief], at)
}

pub fn status(w: &World, about: &[&str], at: i64) -> TestResult<(String, u8)> {
    let verb = GateVerb::Status {
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        about: flags(about),
    };
    call(w, Verb::Gate(verb), at)
}

pub fn lines(w: &World, about: &[&str], at: i64) -> TestResult<(String, u8)> {
    let verb = GateVerb::Lines {
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        about: flags(about),
    };
    call(w, Verb::Gate(verb), at)
}

pub fn say(w: &World, kind: Kind, about: &[&str], at: i64) -> TestResult<(String, u8)> {
    let verb = GateVerb::Say(Say {
        kind,
        id: "review".into(),
        text: "mistyped; meant 12".into(),
        by: "owner".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        about: flags(about),
    });
    call(w, Verb::Gate(verb), at)
}

/// A file beside the world, outside the repository.
pub fn brief(w: &World, name: &str, text: &str) -> TestResult<String> {
    std::fs::write(w.base.join(name), text)?;
    Ok(name.to_owned())
}

pub fn receipts(w: &World) -> TestResult<Vec<PathBuf>> {
    let dir = w.kb.join(format!("runs/{RUN}/gates"));
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)?
        .flatten()
        .map(|e| e.path())
        .collect();
    out.sort();
    Ok(out)
}

pub fn local(w: &World) -> PathBuf {
    w.kb.join(format!(".git/writfold/gates/{RUN}"))
}

pub fn newest(w: &World) -> TestResult<serde_json::Value> {
    let mut found: Vec<serde_json::Value> = Vec::new();
    for path in receipts(w)? {
        found.push(serde_json::from_str(&std::fs::read_to_string(path)?)?);
    }
    found
        .into_iter()
        .max_by_key(|r| r["seq"].as_u64())
        .ok_or_else(|| "no receipt".into())
}

/// The `gate review [...]` lines of a status, in order.
pub fn rows(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| l.starts_with("gate review ["))
        .collect()
}

pub fn has(text: &str, part: &str) -> TestResult {
    match text.contains(part) {
        true => Ok(()),
        false => Err(format!("no {part:?} in:\n{text}").into()),
    }
}

/// The done event the run's plan holds.
pub fn done_event(w: &World) -> TestResult<serde_json::Value> {
    let dir = w.kb.join(format!("runs/{RUN}/plan"));
    let found = std::fs::read_dir(dir)?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.to_string_lossy().contains("done-"))
        .ok_or("no done event")?;
    Ok(serde_json::from_str(&std::fs::read_to_string(found)?)?)
}
