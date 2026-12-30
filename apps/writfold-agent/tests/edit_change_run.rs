//! End-to-end scripted sessions for #1584, #1736, and #1740:
//! - #1584: `run` prints a file, then `edit` with unique `before` succeeds without `read`.
//! - #1736: `edit` alone writes, moves, deletes, and handles startup recovery of a cut-off
//!   multi-file change without writing to disk.
//! - #1740: contained `run` writes 2 files (prints digests + "changed while it ran" + once
//!   "what the command read is not recorded"), then named `edit` succeeds without read while
//!   whole-file `write` is refused until read whole.
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use writfold_runtime::testdir::Dir;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

fn world(name: &str) -> TestResult<(Dir, PathBuf)> {
    let dir = Dir::new(&format!("ecr-{name}"))?;
    for sub in ["kb/inventory/assets", "kb/src", "home", "tmp"] {
        std::fs::create_dir_all(dir.join(sub))?;
    }
    let kb = std::fs::canonicalize(dir.join("kb"))?;
    put(&kb.join("src/a.rs"), "let a = 1;\nlet b = 2;\n")?;
    let git = writfold_runtime::testdir::command("git")
        .arg("-C")
        .arg(&kb)
        .args(["init", "-q"])
        .status()?;
    assert!(git.success());
    Ok((dir, kb))
}

fn run_script(dir: &Dir, kb: &Path, session: &str, script: &Value) -> TestResult<(String, String)> {
    let file = dir.join(format!("{session}.script.json"));
    std::fs::write(&file, script.to_string())?;
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("HOME", dir.join("home"))
        .env("TMPDIR", dir.join("tmp"))
        .env("OPENAI_API_KEY", "not-a-key")
        .current_dir(kb)
        .args([
            "--kb",
            ".",
            "--session",
            session,
            "--script",
            &file.display().to_string(),
        ])
        .output()?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{session}: {stdout}{stderr}");
    let jpath = kb.join(format!(".git/writfold/journal/session-{session}.jsonl"));
    let journal = std::fs::read_to_string(jpath).unwrap_or_default();
    Ok((stdout, journal))
}

fn call(tool: &str, kind: &str, subject: &str, args: Value) -> Value {
    let args = match args {
        Value::Null => String::new(),
        other => other.to_string(),
    };
    json!({"call": {"tool": tool, "kind": kind, "subject": subject, "args": args}})
}

#[test]
fn run_prints_file_then_edit_succeeds_without_read_1584() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let (dir, kb) = world("1584")?;
    let script = json!({
        "prompt": "Print and edit src/a.rs.",
        "turns": [
            [call("run", "shell", "cat src/a.rs", json!({}))],
            [call("edit", "write", "src/a.rs", json!({"before": "a = 1", "after": "a = 42"}))],
            ["done"]
        ]
    });
    let (_out, journal) = run_script(&dir, &kb, "s-1584", &script)?;
    assert_eq!(
        std::fs::read_to_string(kb.join("src/a.rs"))?,
        "let a = 42;\nlet b = 2;\n"
    );
    assert!(journal.contains("sha256 "), "{journal}");
    Ok(())
}

#[test]
fn edit_alone_rewrites_moves_and_deletes_files_1736() -> TestResult {
    let (dir, kb) = world("1736")?;
    let script = json!({
        "prompt": "Rewrite, move, and delete with edit alone.",
        "turns": [
            [call("read", "read", "src/a.rs", Value::Null)],
            [call("edit", "write", "src/a.rs", json!({"write": "let whole = 9;\n"}))],
            [call("edit", "write", "src/a.rs", json!({"move": "src/b.rs"}))],
            [call("edit", "write", "src/b.rs", json!({"delete": true}))],
            ["done"]
        ]
    });
    let (_out, journal) = run_script(&dir, &kb, "s-1736", &script)?;
    assert!(!kb.join("src/a.rs").exists());
    assert!(!kb.join("src/b.rs").exists());
    assert!(
        journal.contains("written whole")
            && journal.contains("src/a.rs -> src/b.rs")
            && journal.contains("moved, bytes unchanged")
            && journal.contains("-> absent"),
        "{journal}"
    );
    Ok(())
}

#[test]
fn contained_run_renews_named_edit_but_refuses_whole_write_until_read_1740() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let (dir, kb) = world("1740")?;
    let script = json!({
        "prompt": "Write two files via run, then splice one and try whole write on the other.",
        "turns": [
            [call("run", "shell", "echo 'line_one' > src/f1.rs && echo 'line_two' > src/f2.rs", json!({"write": true}))],
            [call("edit", "write", "src/f1.rs", json!({"before": "line_one", "after": "line_one_edited"}))],
            [call("edit", "write", "src/f2.rs", json!({"write": "whole_rewrite\n"}))],
            [call("read", "read", "src/f2.rs", Value::Null)],
            [call("edit", "write", "src/f2.rs", json!({"write": "whole_rewrite\n"}))],
            ["done"]
        ]
    });
    let (_out, journal) = run_script(&dir, &kb, "s-1740", &script)?;
    assert_eq!(
        std::fs::read_to_string(kb.join("src/f1.rs"))?,
        "line_one_edited\n"
    );
    assert_eq!(
        std::fs::read_to_string(kb.join("src/f2.rs"))?,
        "whole_rewrite\n"
    );
    assert!(
        journal.contains("changed while it ran: 2 files"),
        "{journal}"
    );
    assert!(
        journal.contains("what the command read is not recorded"),
        "{journal}"
    );
    assert!(journal.contains("was not read whole by you"), "{journal}");
    Ok(())
}

#[test]
fn planted_stop_between_two_writes_recovers_read_only_on_resume_1736() -> TestResult {
    let (dir, kb) = world("stop-recover-1736")?;
    // First start a clean session so the journal exists with valid header lines.
    let init = json!({"prompt": "hi", "turns": [["done"]]});
    let _ = run_script(&dir, &kb, "s-rec", &init)?;

    // Plant a cut-off 2-file change: src/a.rs holds new text, src/b.rs was not created yet.
    let a = kb.join("src/a.rs");
    let b = kb.join("src/b.rs");
    let a_new = b"let a = 99;\n";
    std::fs::write(&a, a_new)?;
    let open = json!({
        "change_open": {
            "call": 77,
            "agent": 0,
            "cells": [
                {"path": "src/a.rs", "canonical": a.display().to_string(), "before": "old",
                 "after": "63974500c64b0492e78b35d618f36222c4c58756a8141c86240343e52a5c3224", "whole": true},
                {"path": "src/b.rs", "canonical": b.display().to_string(), "before": null,
                 "after": "0000000000000000000000000000000000000000000000000000000000000000", "whole": true}
            ]
        }
    });
    // Compute exact sha256 of a_new using sha2? We can also just use sha256sum or let journal match!
    let sum = writfold_runtime::testdir::command("sha256sum")
        .arg(&a)
        .output()?;
    let hex_a = String::from_utf8_lossy(&sum.stdout)
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned();
    let mut open = open;
    open["change_open"]["cells"][0]["after"] = Value::String(hex_a);
    let jpath = kb.join(".git/writfold/journal/session-s-rec.jsonl");
    let mut content = std::fs::read_to_string(&jpath)?;
    content.push_str(&open.to_string());
    content.push('\n');
    std::fs::write(&jpath, content)?;

    // Resume the session: must NOT write src/b.rs, must report src/a.rs holds the new text.
    let resume_script = json!({"prompt": "status?", "turns": [["done"]]});
    let (stdout, journal) = run_script(&dir, &kb, "s-rec", &resume_script)?;
    assert!(!b.exists(), "startup recovery must write nothing to disk");
    assert_eq!(std::fs::read(&a)?, a_new);
    assert!(
        stdout.contains("hold the new text: src/a.rs") && stdout.contains("as before: src/b.rs"),
        "{stdout}"
    );
    assert!(
        journal.contains("\"change_closed\":{\"call\":77}"),
        "{journal}"
    );
    Ok(())
}
