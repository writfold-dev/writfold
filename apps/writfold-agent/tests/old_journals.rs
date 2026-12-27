//! A journal that one of the last releases wrote still resumes (#1837). Each
//! fixture is a session of that release's own binary with a scripted provider
//! and invented content: a parent, two children that each read a file, and
//! either the end of the turn (`whole`) or a kill while the second child's
//! last request was out (`cut`).
use std::path::Path;
use writfold_runtime::testdir::Dir;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const SCRIPT: &str = r#"{"prompt": "and now?", "turns": [[{"text": "still here"}, "done"]]}"#;

fn git(dir: &Path, args: &[&str]) -> TestResult {
    let status = writfold_runtime::testdir::command("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.email=t@example.invalid", "-c", "user.name=t"])
        .args(args)
        .status()?;
    if !status.success() {
        return Err(format!("git {args:?} failed").into());
    }
    Ok(())
}

/// What the current binary prints when it goes on with `journal`, and its
/// exit code.
fn resumed(name: &str, journal: &str) -> TestResult<(String, Option<i32>)> {
    let dir = Dir::new(&format!("old-journal-{name}"))?;
    std::fs::create_dir_all(dir.join("tmp"))?;
    let kb = dir.join("kb");
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    std::fs::write(kb.join("apples.txt"), "three apples\n")?;
    git(&kb, &["init", "-q"])?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "fixture"])?;
    let at = kb.join(".git/writfold/journal");
    std::fs::create_dir_all(&at)?;
    std::fs::write(at.join("session-old.jsonl"), journal)?;
    let script = dir.join("script.json");
    std::fs::write(&script, SCRIPT)?;
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("TMPDIR", dir.join("tmp"))
        .current_dir(&kb)
        .arg("--kb")
        .arg(&kb)
        .args(["--session", "old", "--script"])
        .arg(script)
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    Ok((text, out.status.code()))
}

#[test]
fn journals_of_the_last_releases_resume() -> TestResult {
    let journals = [
        (
            "91.7.1-whole",
            include_str!("fixtures/old-journals/v91.7.1-whole.jsonl"),
        ),
        (
            "91.7.1-cut",
            include_str!("fixtures/old-journals/v91.7.1-cut.jsonl"),
        ),
        (
            "91.7.2-whole",
            include_str!("fixtures/old-journals/v91.7.2-whole.jsonl"),
        ),
        (
            "91.7.2-cut",
            include_str!("fixtures/old-journals/v91.7.2-cut.jsonl"),
        ),
        (
            "91.7.3-whole",
            include_str!("fixtures/old-journals/v91.7.3-whole.jsonl"),
        ),
        (
            "91.7.3-cut",
            include_str!("fixtures/old-journals/v91.7.3-cut.jsonl"),
        ),
        (
            "91.7.4-whole",
            include_str!("fixtures/old-journals/v91.7.4-whole.jsonl"),
        ),
        (
            "91.7.4-cut",
            include_str!("fixtures/old-journals/v91.7.4-cut.jsonl"),
        ),
    ];
    for (name, journal) in journals {
        let (text, code) = resumed(name, journal)?;
        assert_eq!(code, Some(0), "{name}: {text}");
        for wanted in ["resumed ", "still here", "status: done"] {
            assert!(text.contains(wanted), "{name} has no {wanted:?}: {text}");
        }
        // A kill with a request out is said; a session that ended is not.
        let lost = text.contains("a request was out when the session stopped");
        assert_eq!(lost, name.ends_with("-cut"), "{name}: {text}");
    }
    Ok(())
}
