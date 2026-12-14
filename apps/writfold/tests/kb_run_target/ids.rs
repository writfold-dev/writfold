//! A manifest can carry IDs that look like flags, need shell quoting or
//! cannot be represented by a local current-run pointer.
use super::{Fixture, Result, clones};
use serde_json::json;
use std::fs;

fn add(f: &Fixture, id: &str) -> Result {
    let dir = f.0.join("second/runs").join(id);
    fs::create_dir(&dir)?;
    let manifest = json!({
        "run_id": id, "state": "open", "created": "2026-12-04T12:00:00Z",
        "project": "harbor", "task": "unusual ID"
    });
    fs::write(dir.join("manifest.json"), manifest.to_string())?;
    Ok(())
}

#[test]
fn a_multiline_id_never_attaches_to_its_first_line() -> Result {
    let (f, other, _, _) = clones("multiline")?;
    let pointer = f.0.join("second/.git/writfold/current-run");
    add(&f, "A")?;
    add(&f, "A\nB")?;
    let inferred = f.read("writfold kb resume")?;
    assert!(inferred.starts_with(r#"run "A\nB" [open]"#), "{inferred}");
    assert!(!inferred.contains("--here"), "{inferred}");
    let before = f.history("")?;
    let attach = ["writfold", "kb", "resume", "A\nB", "--here"];
    f.call("second", &attach, 3)?;
    assert!(!pointer.exists());
    f.call(
        "second",
        &["writfold", "kb", "checkpoint", "--note", "implicit"],
        3,
    )?;
    f.read(&format!("writfold kb resume {other} --here"))?;
    f.call("second", &attach, 3)?;
    // An explicit checkpoint also makes the run current: it must not
    // publish a tracked change before discovering that this is impossible.
    f.call(
        "second",
        &[
            "writfold",
            "kb",
            "checkpoint",
            "--run",
            "A\nB",
            "--note",
            "explicit",
        ],
        3,
    )?;
    assert_eq!(fs::read_to_string(pointer)?, format!("{other}\n"));
    assert_eq!(f.history("")?, before);

    // The new-run reminder sees both open runs with the same task, but
    // can only offer to attach to A.
    let created = f.call(
        "second",
        &[
            "writfold",
            "kb",
            "checkpoint",
            "--new-run",
            "--project",
            "harbor",
            "--task",
            "unusual ID",
            "--note",
            "started",
        ],
        0,
    )?;
    assert!(created.contains("writfold kb resume A --here"), "{created}");
    assert_eq!(created.matches("--here").count(), 1, "{created}");
    Ok(())
}

/// Exercise both the shell and the real CLI parser, not split_whitespace.
fn follow(f: &Fixture, command: &str) -> Result {
    let args = command.strip_prefix("writfold ").ok_or("not writfold")?;
    let script = format!(r#"exec "$1" {args}"#);
    f.call(
        "second",
        &["sh", "-c", &script, "sh", env!("CARGO_BIN_EXE_writfold")],
        0,
    )?;
    Ok(())
}

#[test]
fn shell_and_parser_keep_the_run_id_in_both_commands() -> Result {
    let (f, other, _, _) = clones("quoted")?;
    let pointer = f.0.join("second/.git/writfold/current-run");
    for (id, here, arg) in [
        ("--json", "--here -- --json", "--run=--json"),
        (
            "it's  $HOME",
            r"'it'\''s  $HOME' --here",
            r"--run 'it'\''s  $HOME'",
        ),
        ("-two words", "--here -- '-two words'", "--run='-two words'"),
    ] {
        add(&f, id)?;
        f.read(&format!("writfold kb resume {other} --here"))?;
        let text = f.call("second", &["writfold", "kb", "resume", "--", id], 0)?;
        let next = text
            .lines()
            .find_map(|l| l.trim().strip_prefix("next: "))
            .ok_or("no gate")?;
        let attach = text
            .lines()
            .find_map(|l| l.split_once("to make it current here: "))
            .ok_or("no attachment")?
            .1;
        assert_eq!(next, format!("writfold kb gate run unit {arg}"));
        assert_eq!(attach, format!("writfold kb resume {here}"));
        let before = f.history(&other)?;
        let target = f.history(id)?;
        follow(&f, next)?;
        assert_ne!(f.history(id)?, target);
        assert_eq!(fs::read_to_string(&pointer)?, format!("{other}\n"));
        follow(&f, attach)?;
        assert_eq!(fs::read_to_string(&pointer)?, format!("{id}\n"));
        f.read("writfold kb checkpoint --note implicit")?;
        assert!(f.history(id)?.contains("implicit"));
        assert_eq!(f.history(&other)?, before);
    }
    Ok(())
}
