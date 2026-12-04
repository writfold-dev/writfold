//! The 200-character cut of a shell subject on the session ledger (#378,
//! site L5 of `docs/writfold/decision-sites.md`). A shell command's line
//! keeps its first 200 characters, and `saw:shell:` reads that prefix as
//! a command. Each case pads a reported command so that character 200
//! falls at one place and asks whether `saw:shell:git push` is met.
//!
//! A cut inside a quote or a here-document keeps the text data, and a
//! command past the cut is never a witness. A cut line says so
//! (`"subject_cut": true`), and its last command, which ran past the cut,
//! is no witness (#387, `Calculus.lineWitness`): a word the cut shortened
//! never reads as a pattern's word.
mod support;

use serde_json::{Value, json};
use std::path::Path;
use support::{NOW, TestResult, World, world};
use writfold_kb::hook::{HookEnv, run};

const RULE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"pushed\"\nevent = \"pre-tool-use\"\ntools = [\"Write\"]\nrequire = [\"saw:shell:git push\"]\naction = \"deny\"\n";
/// The longest subject the ledger keeps (`guard/ledger.rs`).
const CUT: usize = 200;

fn env(w: &World) -> HookEnv {
    HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    }
}

fn event(w: &World, session: &str, name: &str, tool: &str, input: &Value) -> String {
    json!({"session_id": session, "cwd": w.code.display().to_string(),
        "hook_event_name": name, "tool_name": tool, "tool_input": input})
    .to_string()
}

/// `keep` padded so that its last character is character 200 of the
/// line, then `rest`, which the cut drops.
fn padded(keep: &str, rest: &str) -> TestResult<String> {
    let lead = "echo ; ".len() + keep.chars().count();
    let fill = CUT.checked_sub(lead).ok_or("keep is too long")?;
    let line = format!("echo {}; {keep}{rest}", "x".repeat(fill));
    let kept: String = line.chars().take(CUT).collect();
    assert!(kept.ends_with(keep), "{kept}");
    Ok(line)
}

/// Report `command` in a session of its own, then ask whether a write is
/// held: the refusal, `None` when `saw:shell:git push` was met.
fn after(w: &World, session: &str, command: &str) -> TestResult<Option<String>> {
    let shell = json!({ "command": command });
    run(
        "post-tool-use",
        &event(w, session, "PostToolUse", "Bash", &shell),
        &env(w),
    );
    let line =
        std::fs::read_to_string(w.kb.join(format!(".git/writfold/sessions/{session}.jsonl")))?;
    let line: Value = serde_json::from_str(line.trim_end())?;
    let kept = line["subject"].as_str().ok_or("no subject")?;
    assert_eq!(kept.chars().count(), command.chars().count().min(CUT));
    let cut = command.chars().count() > CUT;
    assert_eq!(
        line["subject_cut"].as_bool().unwrap_or(false),
        cut,
        "{line}"
    );
    let write = json!({"file_path": w.code.join("NOTES.md").display().to_string(), "content": "x"});
    let out = run(
        "pre-tool-use",
        &event(w, session, "PreToolUse", "Write", &write),
        &env(w),
    );
    let v: Value = serde_json::from_str(&out.stdout).unwrap_or(Value::Null);
    let decision = &v["hookSpecificOutput"]["permissionDecision"];
    Ok((decision == "deny")
        .then(|| v["hookSpecificOutput"]["permissionDecisionReason"].to_string()))
}

fn rule() -> TestResult<World> {
    let w = world(&[])?;
    let path = w.kb.join(".writfold/guards/pushed.toml");
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
    std::fs::write(path, RULE)?;
    Ok(w)
}

#[test]
fn a_cut_inside_a_quote_or_a_here_document_keeps_the_text_data() -> TestResult {
    let w = rule()?;
    let quoted = [
        ("dq", "echo \"a; git push", " origin\""),
        ("sq", "echo 'a; git push", " origin'"),
        ("heredoc", "cat <<EOF\ngit push", "\nEOF"),
    ];
    for (session, keep, rest) in quoted {
        let whole = format!("{keep}{rest}");
        assert!(after(&w, &format!("{session}-whole"), &whole)?.is_some());
        let line = padded(keep, rest)?;
        assert!(after(&w, session, &line)?.is_some(), "{session} was met");
    }
    Ok(())
}

#[test]
fn a_command_past_the_cut_is_never_a_witness() -> TestResult {
    let w = rule()?;
    let line = padded("cat <<EOF\nbody\nEOF", "\ngit push")?;
    let refused = after(&w, "past", &line)?.ok_or("a command past the cut was met")?;
    assert!(
        refused.contains("the harness has not reported a shell command `git push`"),
        "{refused}"
    );
    assert!(refused.contains("next: run `git push`"), "{refused}");
    Ok(())
}

#[test]
fn a_cut_inside_a_word_never_meets_a_pattern_the_whole_line_does_not() -> TestResult {
    let w = rule()?;
    // The cut word would read as the pattern's last word; the last command
    // of a cut line is no witness (#387), so neither line is met.
    let shortened = [
        ("mirror", "git push", "-mirror origin"),
        ("help", "git push --hel", "p"),
        ("quoted", "git \"push", "-all\""),
    ];
    for (session, keep, rest) in shortened {
        let whole = format!("{keep}{rest}");
        assert!(after(&w, &format!("{session}-whole"), &whole)?.is_some());
        let line = padded(keep, rest)?;
        assert!(after(&w, session, &line)?.is_some(), "{session} was met");
    }
    Ok(())
}

#[test]
fn a_command_before_the_cut_still_meets() -> TestResult {
    let w = rule()?;
    let line = format!("git push; echo {}", "x".repeat(CUT));
    assert_eq!(after(&w, "before", &line)?, None);
    Ok(())
}

#[test]
fn a_last_word_at_the_cut_meets_only_when_it_is_whole() -> TestResult {
    let w = rule()?;
    let exact = padded("git push", "")?;
    assert_eq!(exact.chars().count(), CUT);
    assert_eq!(after(&w, "exact", &exact)?, None);
    let over = padded("git pus", "h")?;
    assert_eq!(over.chars().count(), CUT + 1);
    assert!(after(&w, "over", &over)?.is_some());
    Ok(())
}
