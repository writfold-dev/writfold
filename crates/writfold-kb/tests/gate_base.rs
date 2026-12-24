//! A gate's change base (#507, `docs/rfcs/2026-12-18-gate-change-base.md`):
//! `base = "<revision>"` is handed to the command as `{base}` (the merge
//! base of that revision and the judged commit) and recorded in the
//! receipt. A receipt stops being current when the base moves, and a base
//! that does not resolve to exactly one commit refuses the run.
mod support;

use std::path::{Path, PathBuf};
use support::{NOW, TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;

const RUN: &str = "run-20261101T090000Z-a1b2c3";

fn define(w: &World, id: &str, script: &str, base: Option<&str>) -> TestResult {
    let gates = w.kb.join(".writfold/gates");
    std::fs::create_dir_all(&gates)?;
    let argv = serde_json::to_string(&["sh", "-c", script, "sh", "{base}"])?;
    let plain = serde_json::to_string(&["sh", "-c", script])?;
    let (argv, key) = match base {
        Some(name) => (argv, format!("base = \"{name}\"\n")),
        None => (plain, String::new()),
    };
    let text = format!(
        "schema = \"writfold-gate/1\"\nid = \"{id}\"\nversion = 1\nclass = \"mechanical\"\n{key}argv = {argv}\ntimeout_seconds = 60\nscope = [\"src/ledger.rs\"]\n"
    );
    std::fs::write(gates.join(format!("{id}.toml")), text)?;
    Ok(())
}

fn gate(w: &World, verb: GateVerb, at: i64) -> TestResult<(String, u8)> {
    let mut request = w.request(Verb::Gate(verb));
    request.now = Some(at);
    w.run(&request)
}

fn run_with(w: &World, id: &str, base: Option<&str>, at: i64) -> TestResult<(String, u8)> {
    gate(
        w,
        GateVerb::Run {
            about: Vec::new(),
            id: id.into(),
            run: Some(RUN.into()),
            repo: Some(w.code.clone()),
            record: None,
            base: base.map(str::to_owned),
        },
        at,
    )
}

fn run(w: &World, id: &str, at: i64) -> TestResult<(String, u8)> {
    run_with(w, id, None, at)
}

/// The refusal, whether it came back as an error or as text.
fn refused(result: TestResult<(String, u8)>) -> String {
    match result {
        Ok((text, exit)) => format!("exit {exit}: {text}"),
        Err(e) => format!("{e:?}"),
    }
}

fn status(w: &World, at: i64) -> TestResult<String> {
    let verb = GateVerb::Status {
        about: Vec::new(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    };
    Ok(gate(w, verb, at)?.0)
}

fn state_of(text: &str, id: &str) -> TestResult<String> {
    let prefix = format!("gate {id} [");
    let line =
        (text.lines().find(|l| l.starts_with(&prefix))).ok_or(format!("no {id}:\n{text}"))?;
    Ok(line[prefix.len()..]
        .split(']')
        .next()
        .unwrap_or_default()
        .to_owned())
}

fn receipts(w: &World, id: &str) -> TestResult<Vec<PathBuf>> {
    let dir = w.kb.join(format!("runs/{RUN}/gates"));
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut out: Vec<PathBuf> = (std::fs::read_dir(dir)?.flatten().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with(&format!("{id}-")))
        })
        .collect();
    out.sort();
    Ok(out)
}

fn json(path: &Path) -> TestResult<serde_json::Value> {
    Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
}

fn short(id: &str) -> &str {
    &id[..12]
}

/// `main` is the judged commit; `target` starts at its parent.
fn target_at_parent(w: &World) -> TestResult<(String, String)> {
    let tip = git(&w.code, &["rev-parse", "HEAD"])?;
    let parent = git(&w.code, &["rev-parse", "HEAD~1"])?;
    git(&w.code, &["branch", "target", &parent])?;
    Ok((tip, parent))
}

#[test]
fn the_command_is_handed_the_merge_base_and_the_receipt_records_it() -> TestResult {
    let w = world(&[])?;
    let (_, parent) = target_at_parent(&w)?;
    define(
        &w,
        "changed",
        &format!("test \"$1\" = {parent} && test -n \"$1\""),
        Some("target"),
    )?;
    let (text, exit) = run(&w, "changed", NOW + 60)?;
    assert_eq!(exit, 0, "{text}");
    let found = receipts(&w, "changed")?;
    let [path] = found.as_slice() else {
        return Err(format!("{} receipts", found.len()).into());
    };
    assert_eq!(
        json(path)?["base"],
        serde_json::json!({"given": "target", "commit": parent})
    );
    let text = status(&w, NOW + 120)?;
    assert_eq!(state_of(&text, "changed")?, "satisfied", "{text}");
    assert!(
        text.contains(&format!("base=target@{}", short(&parent))),
        "{text}"
    );
    Ok(())
}

#[test]
fn a_retargeted_base_makes_the_receipt_stale_with_both_commits_named() -> TestResult {
    let w = world(&[])?;
    let (tip, parent) = target_at_parent(&w)?;
    define(&w, "changed", "true", Some("target"))?;
    let (text, exit) = run(&w, "changed", NOW + 60)?;
    assert_eq!(exit, 0, "{text}");
    let bytes = std::fs::read(&receipts(&w, "changed")?[0])?;

    // Only the base moves: the scope's bytes and the definition are as they were.
    git(&w.code, &["branch", "-f", "target", &tip])?;
    let text = status(&w, NOW + 120)?;
    assert_eq!(state_of(&text, "changed")?, "stale", "{text}");
    let why = format!(
        "no longer holds: base target [moved: was {}, now {}]",
        short(&parent),
        short(&tip)
    );
    assert!(text.contains(&why), "{text}");
    assert_eq!(
        std::fs::read(&receipts(&w, "changed")?[0])?,
        bytes,
        "the receipt is never rewritten"
    );

    // The base back where it was: the same receipt is current again.
    git(&w.code, &["branch", "-f", "target", &parent])?;
    let text = status(&w, NOW + 180)?;
    assert_eq!(state_of(&text, "changed")?, "satisfied", "{text}");

    // A base that no longer resolves is owed with its reason, never moved.
    git(&w.code, &["branch", "-D", "target"])?;
    let text = status(&w, NOW + 240)?;
    assert_eq!(state_of(&text, "changed")?, "stale", "{text}");
    assert!(
        text.contains("base target [unresolved: unknown revision]"),
        "{text}"
    );
    Ok(())
}

#[test]
fn a_base_that_does_not_resolve_to_one_commit_refuses_the_run() -> TestResult {
    let w = world(&[])?;
    let marker = w.base.join("ran");
    define(
        &w,
        "changed",
        &format!("touch {}", marker.display()),
        Some("origin/nothing"),
    )?;
    let why = refused(run(&w, "changed", NOW + 60));
    assert!(
        why.contains("gate changed needs a base, and origin/nothing does not resolve to one commit here (unknown revision)"),
        "{why}"
    );
    assert!(why.contains("nothing run or written"), "{why}");
    assert!(!marker.exists(), "the command ran");
    assert!(receipts(&w, "changed")?.is_empty(), "a receipt was written");
    Ok(())
}

#[test]
fn two_merge_bases_refuse_the_run() -> TestResult {
    let w = world(&[])?;
    let first = git(&w.code, &["rev-parse", "HEAD~1"])?;
    for (branch, file) in [("x", "x.txt"), ("y", "y.txt")] {
        git(&w.code, &["checkout", "-q", "-b", branch, &first])?;
        std::fs::write(w.code.join(file), branch)?;
        git(&w.code, &["add", "-A"])?;
        git(&w.code, &["commit", "-q", "-m", branch])?;
    }
    git(&w.code, &["checkout", "-q", "-b", "p", "x"])?;
    git(&w.code, &["merge", "-q", "--no-ff", "-m", "m1", "y"])?;
    git(&w.code, &["checkout", "-q", "-b", "q", "y"])?;
    git(&w.code, &["merge", "-q", "--no-ff", "-m", "m2", "x"])?;
    define(&w, "changed", "true", Some("p"))?;
    let why = refused(run(&w, "changed", NOW + 60));
    assert!(why.contains("(2 merge bases)"), "{why}");
    assert!(receipts(&w, "changed")?.is_empty());
    Ok(())
}

#[test]
fn a_history_cut_by_a_shallow_clone_is_named() -> TestResult {
    let w = world(&[])?;
    let (tip, _) = target_at_parent(&w)?;
    // The judged commit's parents are cut: its history no longer reaches
    // the target's.
    std::fs::write(w.code.join(".git/shallow"), format!("{tip}\n"))?;
    define(&w, "changed", "true", Some("target"))?;
    let why = refused(run(&w, "changed", NOW + 60));
    assert!(why.contains("history cut by a shallow clone"), "{why}");
    Ok(())
}

#[test]
fn a_base_that_moves_while_the_command_runs_makes_the_outcome_unknown() -> TestResult {
    let w = world(&[])?;
    target_at_parent(&w)?;
    define(&w, "changed", "git branch -f target HEAD", Some("target"))?;
    let (text, exit) = run(&w, "changed", NOW + 60)?;
    assert!(
        text.contains("the base changed while the command ran"),
        "{exit}: {text}"
    );
    let found = receipts(&w, "changed")?;
    let value = json(&found[0])?;
    assert_eq!(value["result"]["outcome"], "unknown");
    assert_eq!(value["result"]["subject_moved"], true);
    Ok(())
}

#[test]
fn base_names_another_revision_for_one_receipt_and_only_on_a_gate_that_declares_one() -> TestResult
{
    let w = world(&[])?;
    let (tip, parent) = target_at_parent(&w)?;
    git(&w.code, &["branch", "other", &tip])?;
    define(&w, "changed", "true", Some("target"))?;
    define(&w, "plain", "true", None)?;
    let (text, exit) = run_with(&w, "changed", Some("other"), NOW + 60)?;
    assert_eq!(exit, 0, "{text}");
    let value = json(&receipts(&w, "changed")?[0])?;
    assert_eq!(
        value["base"],
        serde_json::json!({"given": "other", "commit": tip})
    );
    assert_ne!(tip, parent);
    let why = refused(run_with(&w, "plain", Some("other"), NOW + 120));
    assert!(why.contains("declares no base"), "{why}");
    assert!(receipts(&w, "plain")?.is_empty());
    // A gate without the key writes the receipt it always wrote.
    let (text, exit) = run(&w, "plain", NOW + 180)?;
    assert_eq!(exit, 0, "{text}");
    assert!(json(&receipts(&w, "plain")?[0])?.get("base").is_none());
    Ok(())
}

#[test]
fn verify_reruns_at_the_recorded_base_not_todays() -> TestResult {
    let w = world(&[])?;
    let (tip, parent) = target_at_parent(&w)?;
    let script = format!("test \"$1\" = {parent}");
    define(&w, "changed", &script, Some("target"))?;
    let (text, exit) = run(&w, "changed", NOW + 60)?;
    assert_eq!(exit, 0, "{text}");
    git(&w.code, &["branch", "-f", "target", &tip])?;
    let given = receipts(&w, "changed")?[0]
        .strip_prefix(&w.kb)?
        .display()
        .to_string();
    let verify = GateVerb::Verify {
        about: Vec::new(),
        receipt: given,
        repo: None,
    };
    let (text, exit) = gate(&w, verify, NOW + 120)?;
    assert!(exit == 0 && text.contains("[agree]"), "{exit}: {text}");
    Ok(())
}
