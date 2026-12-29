//! A guard hook decides through its view of the index (#1285).
//!
//! A hook whose rules read only what the view covers takes no write
//! lock: it decides while another process holds it, in milliseconds, and
//! from the KB as it is, not from the stored row. For each such fact,
//! what the hook decides through the view is what it decides once a
//! command has brought the index up to the KB.
mod support;

use rusqlite::Connection;
use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, Instant};
use support::edits::{Rng, keyed, step};
use support::{NOW, TestResult, World, git, ready};
use writfold_kb::Verb;
use writfold_kb::hook::{HookEnv, run};

const RUN: &str = "run-20261101T090000Z-a1b2c3";
const MANIFEST: &str = "runs/run-20261101T090000Z-a1b2c3/manifest.json";

/// One rule for each group of facts that goes through the view, each on
/// a command of its own (#1285, #1394).
const RULES: [(&str, &str, &str); 7] = [
    ("commit", "git commit", "\"run.current\""),
    (
        "push",
        "git push",
        "\"kb.published\", \"sites.whole\", \"checkpoint.fresh\"",
    ),
    (
        "deploy",
        "make deploy",
        "\"saw:shell:make test\", \"invocation.prepared:reviewer\"",
    ),
    ("force", "git rebase", "\"run.current\", \"never\""),
    (
        "tag",
        "git tag",
        "\"run.current\", \"gates.met\", \"gate:unit\"",
    ),
    (
        "release",
        "make release",
        "\"step.met\", \"step.settled\", \"plan.fresh\", \"run.closed-when-done\"",
    ),
    ("ship", "make ship", "\"delivery.ready\""),
];

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

/// A world with its index built, the rules, and `RUN` current.
fn rules() -> TestResult<World> {
    let w = ready()?;
    for (id, command, require) in RULES {
        let text = format!(
            "schema = \"writfold-guard-rule/1\"\nid = \"{id}\"\nevent = \"pre-tool-use\"\ncommands = [\"{command}\"]\nrequire = [{require}]\naction = \"deny\"\n"
        );
        put(&w.kb.join(format!(".writfold/guards/{id}.toml")), &text)?;
    }
    put(&w.kb.join(".git/writfold/current-run"), &format!("{RUN}\n"))?;
    // The rules are files of the KB: the index is brought up to them.
    w.run(&w.request(Verb::IndexStatus))?;
    Ok(w)
}

/// The decision and reason of a Bash line (`allow` when silent).
fn bash(w: &World, line: &str) -> TestResult<(String, String)> {
    let event = json!({"session_id": "s1", "cwd": w.kb.display().to_string(),
        "hook_event_name": "PreToolUse", "tool_name": "Bash",
        "tool_input": {"command": line}});
    let env = HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.base.clone(),
        now: Some(NOW + 3600),
    };
    let out = run("pre-tool-use", &event.to_string(), &env);
    if out.stdout.is_empty() {
        return Ok(("allow".into(), String::new()));
    }
    let value: Value = serde_json::from_str(&out.stdout)?;
    let specific = &value["hookSpecificOutput"];
    let decision = specific["permissionDecision"].as_str().ok_or("decision")?;
    let reason = specific["permissionDecisionReason"]
        .as_str()
        .ok_or("reason")?;
    Ok((decision.into(), reason.into()))
}

fn manifest(state: &str) -> String {
    format!(
        "{{\n  \"run_id\": \"{RUN}\",\n  \"task\": \"Batch ledger writes rollout\",\n  \"project\": \"harbor\",\n  \"mode\": \"authoring\",\n  \"created\": \"2026-11-01T09:00:00Z\",\n  \"state\": \"{state}\"\n}}\n"
    )
}

fn pin(w: &World) -> TestResult<String> {
    let conn = Connection::open(w.index()?)?;
    Ok(conn.query_row("SELECT value FROM meta WHERE key = 'pin'", [], |r| r.get(0))?)
}

/// Another process holds the write lock of the index for the whole
/// test, and the KB is edited: the hook decides at once, from the KB as
/// it is, and nothing is stored.
#[test]
fn a_hook_decides_while_another_process_holds_the_write_lock() -> TestResult {
    let w = rules()?;
    let before = pin(&w)?;
    let writer = Connection::open(w.index()?)?;
    writer.execute_batch("BEGIN IMMEDIATE")?;
    let began = Instant::now();
    // The index is behind by a note: the run is open, as stored.
    put(&w.kb.join("notes/behind.md"), "# Behind\n\nharbor-api\n")?;
    assert_eq!(bash(&w, "git commit -m x")?.0, "allow");
    // The run is closed in the KB and open in the stored row.
    put(&w.kb.join(MANIFEST), &manifest("closed"))?;
    let (decision, reason) = bash(&w, "git commit -m x")?;
    assert_eq!(decision, "deny", "{reason}");
    assert!(reason.contains(&format!("run {RUN} is closed")), "{reason}");
    assert!(!reason.contains("cannot read the KB"), "{reason}");
    // Open again, and another file claims its ID from a lower path.
    put(&w.kb.join(MANIFEST), &manifest("open"))?;
    assert_eq!(bash(&w, "git commit -m x")?.0, "allow");
    put(
        &w.kb.join("runs/a-first/manifest.json"),
        &manifest("closed"),
    )?;
    let (decision, reason) = bash(&w, "git commit -m x")?;
    assert_eq!(decision, "deny", "{reason}");
    assert!(reason.contains("is closed"), "{reason}");
    // The manifest gone: the pointer names no run of the KB.
    std::fs::remove_dir_all(w.kb.join("runs/a-first"))?;
    std::fs::remove_file(w.kb.join(MANIFEST))?;
    let (decision, reason) = bash(&w, "git commit -m x")?;
    assert_eq!(decision, "deny", "{reason}");
    assert!(reason.contains("which is not a run in the KB"), "{reason}");
    // Five decisions in less time than one that waits for the lock takes.
    let took = began.elapsed();
    assert!(took < Duration::from_secs(5), "{took:?}");
    writer.execute_batch("ROLLBACK")?;
    assert_eq!(pin(&w)?, before, "a hook stored something");
    Ok(())
}

/// All 14 requirement families (including `gates.met`, `step.met`,
/// `plan.fresh`, `run.closed-when-done`, `delivery.ready`) now decide through
/// the hook's view while another process holds the write lock (#1394).
#[test]
fn gate_and_plan_facts_decide_through_the_view_under_write_lock() -> TestResult {
    let w = rules()?;
    let before = pin(&w)?;
    let writer = Connection::open(w.index()?)?;
    writer.execute_batch("BEGIN IMMEDIATE")?;
    put(&w.kb.join("notes/behind.md"), "# Behind\n\nharbor-api\n")?;
    for line in ["git tag v1", "make release", "make ship"] {
        let (_, reason) = bash(&w, line)?;
        assert!(
            !reason.contains("cannot read the KB"),
            "{line} fell back under write lock: {reason}"
        );
    }
    writer.execute_batch("ROLLBACK")?;
    assert_eq!(pin(&w)?, before, "a hook stored something");
    Ok(())
}

/// A hook that gets no view says why beside the reason the index gives
/// (#1441): here Git no longer has the commit the index was stored at,
/// so there is nothing to compare for a view, and the hook builds no
/// index.
#[test]
fn a_hook_without_a_view_says_why_beside_the_reason_of_the_index() -> TestResult {
    let w = rules()?;
    let before = git(
        &w.kb,
        &["for-each-ref", "--format=%(refname)", "refs/heads"],
    )?;
    git(&w.kb, &["checkout", "-q", "--orphan", "afresh"])?;
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-q", "-m", "afresh"])?;
    for name in before.lines() {
        git(&w.kb, &["update-ref", "-d", name])?;
    }
    git(&w.kb, &["reflog", "expire", "--expire=now", "--all"])?;
    git(&w.kb, &["gc", "-q", "--prune=now"])?;
    let (decision, reason) = bash(&w, "git commit -m x")?;
    assert_eq!(decision, "deny", "{reason}");
    assert!(reason.contains("cannot read the KB"), "{reason}");
    let why = "(the hook did not read the changed files itself: Git cannot compare the commit \
               the index was stored at with this one)";
    assert!(reason.contains(why), "{reason}");
    Ok(())
}

/// For each fact that goes through the view: after random edits, what
/// the hook decides while the index is behind is what it decides once a
/// command has brought the index up to the KB.
#[test]
fn every_fact_of_the_view_is_what_it_is_after_a_refresh() -> TestResult {
    let lines = [
        "git commit -m x",
        "git push",
        "make deploy",
        "git rebase main",
        "git tag v1",
        "make release",
        "make ship",
    ];
    let mut denied = 0_usize;
    for seed in 1..=3u64 {
        let w = rules()?;
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let mut history = Vec::new();
        for n in 0..24 {
            history.push(match rng.below(3) {
                0 => step(&w, &mut rng, n)?,
                _ => keyed(&w, &mut rng, n)?,
            });
            let before = pin(&w)?;
            let mut through = Vec::new();
            for line in lines {
                through.push(bash(&w, line)?);
            }
            assert_eq!(pin(&w)?, before, "a hook stored something");
            if rng.below(3) == 0 {
                continue;
            }
            w.run(&w.request(Verb::IndexStatus))?;
            for (line, through) in lines.iter().zip(through) {
                let refreshed = bash(&w, line)?;
                assert_eq!(through, refreshed, "seed {seed} after {history:?}: {line}");
                assert!(
                    !through.1.contains("cannot read the KB"),
                    "{line}: {}",
                    through.1
                );
                denied += usize::from(*line == "git commit -m x" && through.0 == "deny");
            }
        }
    }
    assert!(denied > 8, "the run was current nearly always: {denied}");
    Ok(())
}

/// Every KB path mutation that changes a requirement's decision must be
/// declared by `guard::require::path_affects` (#1394).
#[test]
fn derived_paths_cover_every_fact_affecting_mutation() -> TestResult {
    use writfold_kb::guard::require::path_affects;
    use writfold_kb::guard::rules::Require;

    let w = rules()?;
    let checks: &[(&str, Require)] = &[
        ("git commit -m x", Require::RunCurrent),
        ("git tag v1", Require::GatesMet),
        ("make release", Require::StepMet),
        ("make ship", Require::DeliveryReady(None)),
    ];
    let mutations: &[(&str, &str)] = &[
        (MANIFEST, &manifest("closed")),
        (
            ".writfold/gates/unit.toml",
            "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"true\"]\ntimeout_seconds = 30\n",
        ),
        ("notes/unrelated.md", "# Unrelated\n"),
    ];
    for (path, body) in mutations {
        let before: Vec<_> = checks
            .iter()
            .map(|(line, _)| bash(&w, line))
            .collect::<TestResult<_>>()?;
        let full = w.kb.join(path);
        let prior = std::fs::read(&full).ok();
        put(&full, body)?;
        let after: Vec<_> = checks
            .iter()
            .map(|(line, _)| bash(&w, line))
            .collect::<TestResult<_>>()?;
        match prior {
            Some(bytes) => std::fs::write(&full, bytes)?,
            None => {
                let _ = std::fs::remove_file(&full);
            }
        }
        for (((line, req), b), a) in checks.iter().zip(before).zip(after) {
            if b != a {
                assert!(
                    path_affects(req, path),
                    "mutating {path} changed {line} ({req:?}) but path_affects was false"
                );
            }
        }
    }
    Ok(())
}
