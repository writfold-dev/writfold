//! `read agent:<path>` over a real session's journal: a subagent's transcript
//! opens with the task its parent gave it (#1110, #1838), at any depth, and
//! each parent reads the children it owns.
use super::*;

const TRANSCRIPTS_SCRIPT: &str = r#"{"prompt": "Hand the work on, then read what was done.",
 "turns": [
  [{"call": {"tool": "spawn", "kind": "spawn", "subject": "alpha", "args": "{\"task\": \"look at the config\"}"}}],
  [{"call": {"tool": "read", "kind": "read", "subject": "agent:main/alpha"}},
   {"call": {"tool": "read", "kind": "read", "subject": "agent:main/alpha/beta"}}],
  [{"text": "Read both."}, "done"]
 ],
 "children": {
  "1": [
   [{"call": {"tool": "spawn", "kind": "spawn", "subject": "beta", "args": "look at the guide"}}],
   [{"call": {"tool": "read", "kind": "read", "subject": "agent:main/alpha/beta"}}],
   [{"text": "Looked."}, "done"]],
  "2": [
   [{"text": "Looked too."}, "done"]]
 }}"#;

#[test]
fn a_transcript_opens_with_the_task_the_parent_gave() -> TestResult {
    let (_dir, kb, run) = world("transcripts")?;
    std::fs::remove_file(kb.join(".writfold/guards/guidelines-first.toml"))?;
    std::fs::remove_file(kb.join(".writfold/guards/look-it-up.toml"))?;
    put(&script_of(&kb), TRANSCRIPTS_SCRIPT)?;
    agent(&kb, &run, "s-transcripts")?;
    let journal = std::fs::read_to_string(journal_of(&kb, "s-transcripts"))?;
    for wanted in [
        "task from the parent: look at the config\\nasked: spawn beta look at the guide",
        "task from the parent: look at the guide\\nsaid: Looked too.",
        "no agent at main/alpha/beta",
    ] {
        assert!(journal.contains(wanted), "{wanted} is not in {journal}");
    }
    Ok(())
}

const LATER_SCRIPT: &str = r#"{"prompt": "Hand the work on, add to it, then read what was done.",
 "turns": [
  [{"call": {"tool": "spawn", "kind": "spawn", "subject": "reviewer", "args": "look at the config"}},
   {"call": {"tool": "send", "kind": "mail", "subject": "main/reviewer", "args": "and at the guide"}}],
  [{"call": {"tool": "read", "kind": "read", "subject": "agent:main/reviewer"}}],
  [{"text": "Read it."}, "done"]
 ],
 "children": {
  "1": [
   [{"call": {"tool": "read", "kind": "read", "subject": "docs/rust.md"}},
    {"call": {"tool": "spawn", "kind": "spawn", "subject": "beta", "args": "look further"}}],
   [{"text": "Looked at both."}, "done"]],
  "2": [
   [{"text": "Looked."}, "done"]]
 }}"#;

/// Calls made as a batch, the subagent's own spawn among them, the parent's
/// later messages and the profile are in the transcript (#1191).
#[test]
fn a_transcript_holds_batched_calls_later_messages_and_the_profile() -> TestResult {
    let (_dir, kb, run) = profiles::profiled("later", "fuel = 6\n")?;
    put(&script_of(&kb), LATER_SCRIPT)?;
    agent(&kb, &run, "s-later")?;
    let journal = std::fs::read_to_string(journal_of(&kb, "s-later"))?;
    let (_, shown) = (journal.split_once("\"text\":\"task from the parent: "))
        .ok_or_else(|| format!("no transcript in {journal}"))?;
    let shown = shown.split('"').next().unwrap_or_default();
    for wanted in [
        "look at the config\\nprofile: reviewer\\n",
        "asked: read docs/rust.md",
        "asked: spawn beta look further",
        "message from the parent: and at the guide",
    ] {
        assert!(shown.contains(wanted), "{wanted} is not in {shown}");
    }
    assert!(
        !shown.contains("Review only the supplied change."),
        "{shown}"
    );
    Ok(())
}
