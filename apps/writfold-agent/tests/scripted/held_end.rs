//! `docs/guide/recipes/held-end.md` as published (#1590): a command gate and
//! a blocking stop rule hold one turn until the end they state is reached,
//! and a turn whose gate never passes ends with work owed.
use super::{TestResult, agent, git, in_order, put, script_of, world};
use std::path::PathBuf;

const GATE: &str = include_str!("../../../../docs/guide/recipes/held-end-gate.toml");
const STOP: &str = include_str!("../../../../docs/guide/recipes/held-end-stop.toml");
const PAGE: &str = include_str!("../../../../docs/guide/recipes/held-end.md");
/// The rehearsal's end: the release note is there.
const DONE: &str = "test -f release/notes.md\n";

/// The world of the other scripts, with the recipe's gate and rule in place
/// of its two rules; `tracked` commits them, as for a project's policy.
fn held(
    name: &str,
    script: &str,
    tracked: bool,
) -> TestResult<(writfold_runtime::testdir::Dir, PathBuf, String)> {
    let (dir, kb, run) = world(name)?;
    std::fs::remove_file(kb.join(".writfold/guards/guidelines-first.toml"))?;
    std::fs::remove_file(kb.join(".writfold/guards/look-it-up.toml"))?;
    put(&kb.join("ci/done.sh"), DONE)?;
    put(&kb.join(".writfold/gates/done.toml"), GATE)?;
    put(&kb.join(".writfold/guards/held-end.toml"), STOP)?;
    git(&kb, &["add", "ci"])?;
    if tracked {
        git(&kb, &["add", ".writfold"])?;
    }
    git(&kb, &["commit", "-q", "-m", "the end"])?;
    put(&script_of(&kb), script)?;
    Ok((dir, kb, run))
}

#[test]
fn the_page_shows_the_files_the_rehearsal_runs() {
    for file in [GATE, STOP] {
        assert!(PAGE.contains(file), "the page does not show:\n{file}");
    }
}

#[test]
fn two_early_answers_are_refused_and_the_turn_settles_once_the_gate_passes() -> TestResult {
    if !writfold_runtime::contain::available() {
        eprintln!("containment is unavailable here; no gate runs, so the rehearsal is skipped");
        return Ok(());
    }
    let script = r#"{"prompt": "Ship the release note.",
 "turns": [
  [{"text": "It is ready."}, "done"],
  [{"call": {"tool": "kb", "kind": "kb", "subject": "gate run done"}}],
  [{"text": "The check still fails."}, "done"],
  [{"call": {"tool": "edit", "kind": "write", "subject": "release/notes.md", "args": "{\"create\": \"Shipped.\\n\"}"}}],
  [{"call": {"tool": "kb", "kind": "kb", "subject": "gate run done"}}],
  [{"text": "The release note is in place."}, "done"]
 ]}"#;
    let (_dir, kb, run) = held("held-end", script, true)?;
    let (text, code) = agent(&kb, &run, "s-held")?;
    in_order(
        &text,
        &[
            "It is ready.",
            "✗ refused at stop",
            "next: writfold kb gate run done",
            "The check still fails.",
            "✗ refused at stop",
            "release/notes.md",
            "The release note is in place.",
            "status: done",
        ],
    );
    assert_eq!(text.matches("✗ refused at stop").count(), 2, "{text}");
    assert_eq!(code, 0, "{text}");
    Ok(())
}

#[test]
fn a_gate_that_never_passes_ends_the_turn_with_work_owed() -> TestResult {
    // The harness continues a refused turn twice: the third refusal ends it,
    // and the fourth answer is never asked for.
    let answers = [r#"[{"text": "It is ready."}, "done"]"#; 4].join(",");
    let script = format!(r#"{{"prompt": "Ship the release note.", "turns": [{answers}]}}"#);
    let (_dir, kb, run) = held("held-end-owed", &script, false)?;
    let (text, code) = agent(&kb, &run, "s-owed-end")?;
    assert_eq!(text.matches("✗ refused at stop").count(), 3, "{text}");
    assert!(text.contains("status: ended with work owed"), "{text}");
    assert!(!text.contains("status: done"), "{text}");
    assert_eq!(code, 3, "{text}");
    Ok(())
}
