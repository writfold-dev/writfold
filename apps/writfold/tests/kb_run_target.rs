//! A second clone has the run history but no current pointer (#420).
#[path = "kb_run_target/ids.rs"]
mod ids;
mod own_home;

use serde_json::Value;
use std::path::{Path, PathBuf};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Fixture {
    fn call(&self, cwd: &str, args: &[&str], exit: i32) -> Result<String> {
        let (program, args) = args.split_first().ok_or("missing program")?;
        let bin = match *program {
            "writfold" => env!("CARGO_BIN_EXE_writfold"),
            "git" => "git",
            "sh" => "sh",
            _ => return Err("unexpected program".into()),
        };
        let out = crate::own_home::command(bin)
            .current_dir(self.0.join(cwd))
            .env_clear()
            .env("HOME", &self.0)
            .env("PATH", std::env::var_os("PATH").ok_or("PATH")?)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "fixture")
            .env("GIT_AUTHOR_EMAIL", "fixture@example.invalid")
            .env("GIT_COMMITTER_NAME", "fixture")
            .env("GIT_COMMITTER_EMAIL", "fixture@example.invalid")
            .args(args)
            .output()?;
        assert_eq!(out.status.code(), Some(exit), "{bin} {args:?}: {out:?}");
        Ok(String::from_utf8(out.stdout)?)
    }

    fn read(&self, cmd: &str) -> Result<String> {
        self.call("second", &cmd.split_whitespace().collect::<Vec<_>>(), 0)
    }

    fn start(&self, day: u8) -> Result<String> {
        let text = self.call(
            "first",
            &[
                "writfold",
                "kb",
                "checkpoint",
                "--new-run",
                "--project",
                "harbor",
                "--task",
                "handover",
                "--note",
                "started",
            ],
            0,
        )?;
        let id = text.split_whitespace().nth(1).ok_or("no run")?;
        // Distinct activity times, even when all three writes share a second.
        let month = format!("{}-{}", &id[4..8], &id[8..10]);
        let run_dir = self.0.join(format!("first/runs/{month}/{id}"));
        let _ = std::fs::remove_dir_all(run_dir.join("checkpoints"));
        std::fs::write(
            run_dir.join("checkpoint.md"),
            format!("## 2026-12-0{day}T12:00:00Z\n\nstarted\n"),
        )?;
        Ok(id.into())
    }

    fn history(&self, id: &str) -> Result<String> {
        // Compare paths and contents, including new untracked receipts.
        let flat = self.0.join("second/runs").join(id);
        let dir = match (id.get(4..8), id.get(8..10)) {
            (Some(y), Some(m)) if id.starts_with("run-") => {
                let month = self.0.join("second/runs").join(format!("{y}-{m}")).join(id);
                if month.exists() { month } else { flat }
            }
            _ => flat,
        };
        let mut rows = Vec::new();
        files(&dir, &mut rows)?;
        rows.sort();
        Ok(rows.join("\n"))
    }
}

fn files(dir: &Path, out: &mut Vec<String>) -> Result {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            files(&path, out)?;
        } else {
            out.push(format!(
                "{}: {}",
                path.display(),
                std::fs::read_to_string(&path)?
            ));
        }
    }
    Ok(())
}

fn clones(case: &str) -> Result<(Fixture, String, String, String)> {
    let path = std::env::temp_dir().join(format!("wf-second-clone-{case}-{}", std::process::id()));
    std::fs::create_dir(&path)?;
    let f = Fixture(path);
    f.call("", &["git", "init", "-q", "-b", "main", "first"], 0)?;
    f.call("first", &["writfold", "kb", "init"], 0)?;
    let first = f.0.join("first");
    assert!(!first.join(".writfold/gates/unit.toml").exists());
    let a = f.start(1)?;
    let b = f.start(2)?;
    let closed = f.start(3)?;
    f.call(
        "first",
        &["writfold", "kb", "status", &closed, "--set", "closed"],
        0,
    )?;
    std::fs::create_dir_all(first.join(".writfold/gates"))?;
    std::fs::create_dir(first.join("harbor"))?;
    std::fs::write(first.join("harbor/README.md"), "# Harbor\n")?;
    std::fs::write(first.join("harbor/STATUS.md"), "# Harbor status\n")?;
    std::fs::write(
        first.join(".writfold/gates/unit.toml"),
        r#"schema = "writfold-gate/1"
id = "unit"
version = 1
class = "mechanical"
argv = ["true"]
timeout_seconds = 30
scope = ["harbor/**"]
"#,
    )?;
    f.call("first", &["git", "add", "-A"], 0)?;
    f.call("first", &["git", "commit", "-qm", "three runs"], 0)?;
    f.call(
        "",
        &["git", "clone", "-q", "--no-local", "first", "second"],
        0,
    )?;
    Ok((f, a, b, closed))
}

fn command(f: &Fixture, selection: &str, id: &str) -> Result<String> {
    let text = f.read(selection)?;
    let cmd = text
        .lines()
        .find_map(|s| s.trim().strip_prefix("next: "))
        .ok_or("no next")?;
    assert_eq!(cmd, format!("writfold kb gate run unit --run {id}"));
    for (query, exit) in [
        (format!("{selection} --json"), 0),
        (format!("writfold kb resume {id} --packet --json"), 0),
        // Unlike a complete handover, status flags the unmet gate.
        (format!("writfold kb gate status --run {id} --json"), 2),
    ] {
        let text = f.call(
            "second",
            &query.split_whitespace().collect::<Vec<_>>(),
            exit,
        )?;
        let json: Value = serde_json::from_str(&text)?;
        let gate = json["rows"]
            .as_array()
            .ok_or("rows")?
            .iter()
            .find(|r| r["kind"] == "gate")
            .ok_or("gate")?;
        assert!(
            gate["more"]
                .as_array()
                .ok_or("more")?
                .iter()
                .any(|m| m["label"] == "next" && m["text"] == cmd),
            "{json}"
        );
    }
    Ok(cmd.to_owned())
}

#[test]
fn displayed_run_survives_a_missing_then_different_pointer() -> Result {
    let (f, a, b, closed) = clones("pointer")?;
    let pointer = f.0.join("second/.git/writfold/current-run");
    let histories = || -> Result<_> { Ok((f.history(&a)?, f.history(&b)?, f.history(&closed)?)) };
    let before = histories()?;
    let project = f.call("second/harbor", &["writfold", "kb", "resume"], 0)?;
    assert!(project.contains(&format!("newest activity in this project: {closed} is closed; choose with writfold kb runs --open")), "{project}");
    f.call(
        "second",
        &["writfold", "kb", "resume", &closed, "--here"],
        3,
    )?;
    let inferred = f.read("writfold kb resume")?;
    assert!(
        inferred.contains(&format!("newest non-closed run: {b}")),
        "{inferred}"
    );
    assert!(inferred.contains(&format!("writfold kb resume {b} --here")));
    let next = command(&f, "writfold kb resume", &b)?;
    assert!(!pointer.exists());
    assert_eq!(histories()?, before);
    f.read(&next)?;
    let after_b = histories()?;
    assert_eq!(before.0, after_b.0);
    assert_ne!(before.1, after_b.1);
    assert_eq!(before.2, after_b.2);
    assert!(!pointer.exists());
    f.read(&format!("writfold kb resume {b} --here"))?;
    let named = format!("writfold kb resume {a}");
    let next = command(&f, &named, &a)?;
    assert_eq!(std::fs::read_to_string(&pointer)?.trim(), b);
    assert_eq!(histories()?, after_b);
    f.read(&next)?;
    let after_a = histories()?;
    assert_ne!(after_a.0, after_b.0);
    assert_eq!(after_a.1, after_b.1);
    assert_eq!(after_a.2, after_b.2);
    assert!(
        f.read("writfold kb resume")?
            .contains(&format!("local current-run pointer: {b}"))
    );
    f.read(&format!("{named} --here"))?;
    assert_eq!(std::fs::read_to_string(pointer)?.trim(), a);
    assert_eq!(histories()?, after_a);
    Ok(())
}
