//! `saw:file.read.whole:` (#371, RFC 2026-12-04-read-extent): reads that,
//! taken in the ledger's order, returned every line of a file, from the
//! line counts the harness reported with each read (Claude Code's
//! `tool_response.file.startLine`, `numLines`, `totalLines`). One test per
//! row of the RFC's table, the `guard record --lines` route, a binding
//! that reports no extent (`unknown`, and said beforehand by `kb lint` and
//! `guard status`), and `saw:file.read:` unchanged.
mod support;

use serde_json::{Value, json};
use std::path::Path;
use support::{NOW, TestResult, World, ready};
use writfold_kb::guard::check::{Args, run as check};
use writfold_kb::guard::{GuardVerb, record};
use writfold_kb::hook::{HookEnv, run};

const RULE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"whole\"\nevent = \"pre-tool-use\"\ntools = [\"Edit\", \"edit\"]\npaths = [\"**/*.rs\"]\nrequire = [\"saw:file.read.whole:docs/*.md\"]\naction = \"deny\"\n";
/// A harness whose binding maps no line counts.
const SILENT: &str = "schema = \"writfold-harness/1\"\nid = \"other\"\nsession = \"sessionId\"\ntool = \"toolName\"\ninput = \"args\"\nfile_read = [\"view: path\"]\nfile_write = [\"edit: path\"]\nreports = [\"file.read\", \"file.write\"]\n";

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

fn env(w: &World) -> HookEnv {
    HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    }
}

/// A world with the rule and a guide of `lines` lines.
fn setup(lines: usize) -> TestResult<(World, String)> {
    let w = ready()?;
    put(&w.kb.join(".writfold/guards/whole.toml"), RULE)?;
    let guide = w.code.join("docs/rust.md");
    put(&guide, &"a line\n".repeat(lines))?;
    Ok((w, guide.display().to_string()))
}

/// Claude Code reported a `Read` of `file` in session `s`; `counts` are
/// its `tool_response.file` line counts, `None` for a text reply without counts.
fn read(w: &World, s: &str, file: &str, counts: Option<(u64, u64, u64)>) {
    let response = match counts {
        Some((first, returned, total)) => json!({"type": "text", "file": {"filePath": file,
            "content": "…", "startLine": first, "numLines": returned, "totalLines": total}}),
        None => json!({"type": "text", "file": {"filePath": file, "content": "…"}}),
    };
    let e = json!({"session_id": s, "cwd": w.code.display().to_string(),
        "hook_event_name": "PostToolUse", "tool_name": "Read",
        "tool_input": {"file_path": file}, "tool_response": response});
    run("post-tool-use", &e.to_string(), &env(w));
}

/// The refusal of an edit in session `s`, `None` when it passed.
fn edit(w: &World, s: &str) -> Option<String> {
    let input = json!({"file_path": w.code.join("src/lib.rs").display().to_string(),
        "old_string": "a", "new_string": "b"});
    let e = json!({"session_id": s, "cwd": w.code.display().to_string(),
        "hook_event_name": "PreToolUse", "tool_name": "Edit", "tool_input": input});
    let out = run("pre-tool-use", &e.to_string(), &env(w));
    let v: Value = serde_json::from_str(&out.stdout).unwrap_or(Value::Null);
    let decision = &v["hookSpecificOutput"]["permissionDecision"];
    (decision == "deny").then(|| v["hookSpecificOutput"]["permissionDecisionReason"].to_string())
}

#[test]
fn a_whole_read_meets_until_the_file_changes() -> TestResult {
    let (w, guide) = setup(411)?;
    let none = edit(&w, "a").ok_or("an edit passed with no read")?;
    assert!(
        none.contains("has not reported a whole read of docs/*.md"),
        "{none}"
    );
    assert!(none.contains("without a range"), "{none}");
    read(&w, "a", &guide, Some((1, 411, 411)));
    assert_eq!(edit(&w, "a"), None);
    let line = std::fs::read_to_string(w.kb.join(".git/writfold/sessions/a.jsonl"))?;
    assert!(
        line.contains("\"lines\":{\"first\":1,\"returned\":411,\"total\":411}"),
        "{line}"
    );
    put(Path::new(&guide), "changed\n")?;
    let stale = edit(&w, "a").ok_or("a stale whole read passed")?;
    assert!(stale.contains("has changed since"), "{stale}");
    Ok(())
}

#[test]
fn reads_in_order_that_reach_the_last_line_meet() -> TestResult {
    let (w, guide) = setup(2411)?;
    read(&w, "b", &guide, Some((1, 2000, 2411)));
    let part = edit(&w, "b").ok_or("the first part met")?;
    assert!(
        part.contains("reported reads of docs/rust.md by main since the context was last cut that reach line 2000 of 2411, not the whole file"),
        "{part}"
    );
    assert!(part.contains("from line 2001"), "{part}");
    read(&w, "b", &guide, Some((2001, 411, 2411)));
    assert_eq!(edit(&w, "b"), None);
    read(&w, "c", &guide, Some((1, 2000, 2411)));
    read(&w, "c", &guide, Some((1500, 912, 2411)));
    assert_eq!(edit(&w, "c"), None, "overlapping reads in order meet");
    Ok(())
}

#[test]
fn a_range_a_gap_or_another_order_never_meets() -> TestResult {
    let (w, guide) = setup(2411)?;
    read(&w, "d", &guide, Some((1, 40, 2411)));
    let range = edit(&w, "d").ok_or("a ranged read met")?;
    assert!(range.contains("reach line 40 of 2411"), "{range}");
    assert!(range.contains("from line 41"), "{range}");
    read(&w, "e", &guide, Some((1, 2000, 2411)));
    read(&w, "e", &guide, Some((2100, 312, 2411)));
    let gap = edit(&w, "e").ok_or("reads with a gap met")?;
    assert!(gap.contains("reach line 2000 of 2411"), "{gap}");
    read(&w, "f", &guide, Some((2001, 411, 2411)));
    read(&w, "f", &guide, Some((1, 2000, 2411)));
    let order = edit(&w, "f").ok_or("reads out of order met")?;
    assert!(order.contains("from line 2001"), "{order}");
    Ok(())
}

#[test]
fn a_read_without_counts_never_meets() -> TestResult {
    let (w, guide) = setup(10)?;
    read(&w, "g", &guide, None);
    let untold = edit(&w, "g").ok_or("a read without counts met")?;
    assert!(
        untold.contains("reported a read of docs/rust.md by main since the context was last cut without saying how much it returned"),
        "{untold}"
    );
    let plain = "schema = \"writfold-guard-rule/1\"\nid = \"whole\"\nevent = \"pre-tool-use\"\ntools = [\"Edit\"]\npaths = [\"**/*.rs\"]\nrequire = [\"saw:file.read:docs/*.md\"]\naction = \"deny\"\n";
    put(&w.kb.join(".writfold/guards/whole.toml"), plain)?;
    assert_eq!(edit(&w, "g"), None, "the plain word is met by any read");
    Ok(())
}

#[test]
fn guard_record_states_the_extent_with_lines() -> TestResult {
    let (w, guide) = setup(30)?;
    let args = |lines: Option<&str>| Args {
        kind: Some("file.read".into()),
        path: Some(guide.clone()),
        session: Some("h".into()),
        lines: lines.map(str::to_owned),
        ..Args::default()
    };
    let out = record::run(&args(None), &env(&w));
    assert_eq!(out.exit, 0, "{}", out.stderr);
    let untold = edit(&w, "h").ok_or("a record without counts met")?;
    assert!(
        untold.contains("without saying how much it returned"),
        "{untold}"
    );
    let out = record::run(&args(Some("1,30,30")), &env(&w));
    assert_eq!(out.exit, 0, "{}", out.stderr);
    assert_eq!(edit(&w, "h"), None);
    let bad = record::run(&args(Some("1,30")), &env(&w));
    assert_eq!(bad.exit, 1);
    assert!(
        bad.stderr.contains("FIRST,RETURNED,TOTAL"),
        "{}",
        bad.stderr
    );
    let shell = Args {
        kind: Some("shell".into()),
        command: Some("cat docs/rust.md".into()),
        ..args(Some("1,30,30"))
    };
    assert_eq!(record::run(&shell, &env(&w)).exit, 1);
    Ok(())
}

#[test]
fn a_binding_that_reports_no_extent_is_unknown_and_said_beforehand() -> TestResult {
    let (w, _) = setup(10)?;
    put(&w.kb.join(".writfold/harness/other.toml"), SILENT)?;
    let event = json!({"sessionId": "i", "toolName": "edit", "cwd": w.code.display().to_string(),
        "args": {"path": w.code.join("src/lib.rs").display().to_string()}});
    let args = Args {
        from_event: Some(event.to_string()),
        harness: Some("other".into()),
        json: true,
        ..Args::default()
    };
    let out = check(&args, &env(&w));
    assert!(
        out.stdout
            .contains("it does not report how much of a file a read returned"),
        "{}",
        out.stdout
    );
    assert!(out.stdout.contains("\"deny\""), "{}", out.stdout);
    let mut lint = w.request(writfold_kb::Verb::Lint {
        paths: Vec::new(),
        repo: None,
        records: false,
        deny_warnings: false,
        rename: None,
    });
    lint.json = true;
    let linted = writfold_kb::run(&lint)?;
    assert!(
        linted.text.contains("policy.unmeetable-here"),
        "{}",
        linted.text
    );
    let status = writfold_kb::run(&w.request(writfold_kb::Verb::Guard(GuardVerb::Status)))?;
    assert!(status.text.contains("unmeetable-here"), "{}", status.text);
    assert!(
        status
            .text
            .contains("under the binding other no read reports how much it returned"),
        "{}",
        status.text
    );
    Ok(())
}
