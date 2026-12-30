//! Checkpoint counts, not gate IDs, distinguish adjacent run-record windows.
use super::{diverge, merge, revise, success, unresolved};
use crate::helpers::{RUN, advance, call, put, set};
use crate::support::{TestResult, World, world};
use serde_json::Value;
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;
use writfold_kb::write::Write;
use writfold_kb::write::run::Checkpoint;

fn records(work: &str) -> TestResult<World> {
    let w = configured(&format!("\"start:\", \"research: backfill\", \"{work}\""))?;
    success(advance(&w)?);
    Ok(w)
}

fn configured(steps: &str) -> TestResult<World> {
    let w = world(&[])?;
    put(
        &w,
        ".writfold/gates/backfill.toml",
        "schema = \"writfold-gate/1\"\nid = \"backfill\"\nversion = 1\nclass = \"run-record\"\nrequire = [\"research.backfilled\"]\n",
    )?;
    put(
        &w,
        ".writfold/plans/change.toml",
        &format!("schema = \"writfold-plan/1\"\nname = \"change\"\nsteps = [{steps}]\n"),
    )?;
    put(
        &w,
        ".writfold/plans/extra.toml",
        "schema = \"writfold-plan/1\"\nname = \"extra\"\nsteps = [\"child: backfill\"]\n",
    )?;
    success(set(&w, "change")?);
    Ok(w)
}

fn backfill(w: &World, task: &str) -> TestResult {
    let checkpoint = Write::Checkpoint(Checkpoint {
        run: Some(RUN.into()),
        new_run: None,
        note: format!(
            "Checked {task} ⟦cite kind=record path=ktlo/2026/hbr-101-slow-ledger-flush.md state=in-progress⟧"
        ),
        artifacts: Vec::new(),
    });
    success(call(w, Verb::Write(checkpoint))?);
    let gate = GateVerb::Run {
        id: "backfill".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        record: None,
        base: None,
    };
    success(call(w, Verb::Gate(gate))?);
    Ok(())
}

fn checkpoint_count(w: &World, file: &str) -> TestResult<u64> {
    let dir = w.kb.join(format!("runs/{RUN}/plan"));
    let exact = dir.join(format!("{file}.json"));
    let path = if exact.is_file() {
        exact
    } else {
        let prefix = format!("{file}~");
        std::fs::read_dir(&dir)?
            .flatten()
            .map(|e| e.path())
            .find(|p| {
                p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                    n.strip_prefix(&prefix)
                        .and_then(|s| s.strip_suffix(".json"))
                        .is_some_and(|hex| {
                            hex.len() == 8 && hex.bytes().all(|b| b.is_ascii_hexdigit())
                        })
                })
            })
            .ok_or_else(|| format!("{file}*.json not found"))?
    };
    let event: Value = serde_json::from_slice(&std::fs::read(path)?)?;
    event["records"]["entries"]
        .as_u64()
        .ok_or_else(|| "missing checkpoint count".into())
}

#[test]
fn merged_parent_cannot_rewind_the_checkpoint_boundary_and_reuse_the_child_receipt() -> TestResult {
    let w = records("work:")?;
    revise(&w, "work", "research")?;
    let other = diverge(&w)?;
    success(advance(&w)?);
    backfill(&other, "child")?;
    success(advance(&other)?);
    merge(&w, &other)?;
    // Post-order is child then work. Using work's older end for research
    // would give research exactly the window already checked for the child.
    let parent = checkpoint_count(&w, "done-change.1~work")?;
    let splice = checkpoint_count(&w, "splice-change.1~work~extra.1")?;
    let child = checkpoint_count(&w, "done-change.1~work~extra.1~child")?;
    assert_eq!(splice, parent);
    assert_eq!(child.checked_sub(parent), Some(1));
    unresolved(&w)
}

#[test]
fn returning_to_the_first_root_step_cannot_reuse_the_child_window() -> TestResult {
    let w = configured("\"research: backfill\", \"work: backfill\"")?;
    revise(&w, "work", "research")?;
    let other = diverge(&w)?;
    backfill(&other, "child")?;
    let text = success(advance(&other)?);
    assert!(
        text.contains("change#1/work [current] owes: backfill [stale]"),
        "{text}"
    );
    backfill(&other, "parent")?;
    success(advance(&other)?);
    Ok(())
}

#[test]
fn swapping_open_steps_preserves_the_same_window_until_the_first_close() -> TestResult {
    let w = records("work: backfill")?;
    backfill(&w, "work")?;
    revise(&w, "work", "research")?;
    let text = success(advance(&w)?);
    assert!(
        text.contains("change#1/work [done] backfill [satisfied]"),
        "{text}"
    );
    assert!(
        text.contains("change#1/research [current] owes: backfill [stale]"),
        "{text}"
    );
    Ok(())
}
