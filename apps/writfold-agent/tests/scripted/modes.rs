//! Auto mode and the two harness files (#550): a scripted session has no
//! operator, so what auto holds runs and what asks is refused.
use super::*;

const AUTO_SCRIPT: &str = r#"{"prompt": "Read, change, run, then reach out.",
 "turns": [
  [{"call": {"tool": "read", "kind": "read", "subject": "docs/rust.md"}}],
  [{"call": {"tool": "read", "kind": "read", "subject": "src/config.rs"}}],
  [{"call": {"tool": "edit", "kind": "write", "subject": "src/config.rs", "args": "{\"before\": \"DEFAULT_MS: u64 = 5\", \"after\": \"DEFAULT_MS: u64 = 6\"}"}}],
  [{"call": {"tool": "run", "kind": "shell", "subject": "wc -l < src/config.rs"}}],
  [{"call": {"tool": "run", "kind": "shell", "subject": "echo hi", "args": "{\"outside\":true,\"why\":\"test\"}"}}],
  ["done"]
 ]}"#;

#[test]
fn auto_runs_reads_an_edit_and_a_contained_run_and_stops_at_outside() -> TestResult {
    let (_dir, kb, run) = world("auto")?;
    put(&script_of(&kb), AUTO_SCRIPT)?;
    let (said, _) = agent(&kb, &run, "s-auto")?;
    in_order(
        &said,
        &[
            "Read(src/config.rs)",
            "Edit(src/config.rs)",
            "Run(wc -l < src/config.rs)",
            "Run(echo hi)",
            "there is no operator",
            "none without an operator",
        ],
    );
    assert!(!said.contains("waits for the operator"), "{said}");
    let config = std::fs::read_to_string(kb.join("src/config.rs"))?;
    assert!(config.contains("DEFAULT_MS: u64 = 6;"), "{config}");
    Ok(())
}

#[test]
fn a_project_file_that_says_held_starts_no_turn_and_names_its_line() -> TestResult {
    let (_dir, kb, run) = world("held")?;
    put(&script_of(&kb), AUTO_SCRIPT)?;
    put(
        &kb.join(".writfold/harness.toml"),
        "schema = \"writfold-harness/1\"\n[hold]\nscopes = [\"network\"]\n",
    )?;
    let (text, code) = agent(&kb, &run, "s-held")?;
    assert_ne!(code, 0, "{text}");
    assert!(text.contains("harness.toml: line 2"), "{text}");
    assert!(text.contains("cannot have `[hold]`"), "{text}");
    assert!(!text.contains("● Read("), "{text}");
    Ok(())
}

#[test]
fn a_project_that_turns_changes_off_refuses_an_edit_without_a_question() -> TestResult {
    let (_dir, kb, run) = world("off")?;
    put(&script_of(&kb), AUTO_SCRIPT)?;
    put(
        &kb.join(".writfold/harness.toml"),
        "schema = \"writfold-harness/1\"\n[never]\nscopes = [\"change\"]\n",
    )?;
    let (said, _) = agent(&kb, &run, "s-off")?;
    assert!(
        said.contains("this project's .writfold/harness.toml turns off"),
        "{said}"
    );
    let config = std::fs::read_to_string(kb.join("src/config.rs"))?;
    assert!(config.contains("DEFAULT_MS: u64 = 5;"), "{config}");
    Ok(())
}
