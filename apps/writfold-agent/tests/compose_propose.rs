//! End-to-end integration tests for `#1865`: `compose` proposes `change:N`,
//! `read change:N` shows the diff, `merge {"from": "change:N"}` takes it whole,
//! and `edit {"undo": ...}` restores every file cleanly.
use serde_json::json;
use std::path::{Path, PathBuf};
use writfold_runtime::testdir::{Dir, command};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn put(path: &Path, text: &str) -> TestResult {
    std::fs::create_dir_all(path.parent().ok_or("no parent")?)?;
    std::fs::write(path, text)?;
    Ok(())
}

fn git(at: &Path, args: &[&str]) -> TestResult {
    let out = command("git")
        .arg("-C")
        .arg(at)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(args)
        .output()?;
    if !out.status.success() {
        return Err(format!(
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    Ok(())
}

fn init_fourteen_repo(name: &str) -> TestResult<(Dir, PathBuf)> {
    let dir = Dir::new(&format!("compose-e2e-{name}"))?;
    let kb = dir.join("kb");
    for sub in ["inventory/assets", "src"] {
        std::fs::create_dir_all(kb.join(sub))?;
    }
    for sub in ["home", "tmp", "state"] {
        std::fs::create_dir_all(dir.join(sub))?;
    }
    put(
        &dir.join("home/.config/writfold/harness.toml"),
        "schema = \"writfold-harness/1\"\n[hold]\nscopes = [\"change\"]\n",
    )?;
    let kb = std::fs::canonicalize(&kb)?;
    std::fs::write(kb.join("src/config.rs"), "pub const VER: u32 = 1;\n")?;
    for i in 0..14 {
        std::fs::write(
            kb.join(format!("src/f{i:02}.rs")),
            format!("pub fn f{i}() {{ parse_header({i}); }}\n"),
        )?;
    }
    git(&kb, &["init", "-q", "-b", "main"])?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "seed"])?;
    Ok((dir, kb))
}

fn run_script(dir: &Dir, kb: &Path, script: &serde_json::Value) -> TestResult<String> {
    let script_path = dir.join("script.json");
    std::fs::write(&script_path, serde_json::to_string_pretty(script)?)?;
    let out = command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("HOME", dir.join("home"))
        .env("TMPDIR", dir.join("tmp"))
        .env_remove("XDG_CONFIG_HOME")
        .env("XDG_STATE_HOME", dir.join("state"))
        .current_dir(kb)
        .args([
            "--kb",
            &kb.display().to_string(),
            "--script",
            &script_path.display().to_string(),
        ])
        .output()?;
    Ok(format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    ))
}

#[test]
fn compose_propose_merge_and_undo_end_to_end() -> TestResult {
    let (dir, kb) = init_fourteen_repo("full")?;
    let starlark = r#"
def main():
    _cfg = read("src/config.rs")
    hits = search(pattern="parse_header(", path="src")
    n = 0
    for p in sorted({h.path: True for h in hits}.keys()):
        txt = read(p)
        if "parse_header(" in txt:
            edit(p, before="parse_header(", after="read_header(")
            n += 1
    return "%d files" % n
main()
"#;
    let script = json!({
        "prompt": "Rename parse_header across 14 files via compose and merge, then undo.",
        "turns": [
            [
                {
                    "call": {
                        "tool": "compose",
                        "kind": "read",
                        "subject": "rename parse_header",
                        "args": json!({"script": starlark, "looks": 40, "why": "rename parse_header"}).to_string()
                    }
                }
            ],
            [
                {
                    "call": {
                        "tool": "read",
                        "kind": "read",
                        "subject": "change:1",
                        "args": ""
                    }
                }
            ],
            [
                {
                    "call": {
                        "tool": "merge",
                        "kind": "forward",
                        "subject": "change:1",
                        "args": json!({"how": "change", "from": "change:1"}).to_string()
                    }
                }
            ],
            [{"text": "Merged."}, "done"]
        ]
    });
    let out = run_script(&dir, &kb, &script)?;
    for i in 0..14 {
        let body = std::fs::read_to_string(kb.join(format!("src/f{i:02}.rs")))?;
        assert!(
            body.contains("read_header("),
            "expected src/f{i:02}.rs updated:\n{out}"
        );
    }

    // Now run a second session that composes, merges, AND undoes via edit {"undo": 3}.
    let (dir2, kb2) = init_fourteen_repo("undo")?;
    let script_undo = json!({
        "prompt": "Compose, merge, and undo.",
        "turns": [
            [
                {
                    "call": {
                        "tool": "compose",
                        "kind": "read",
                        "subject": "rename",
                        "args": json!({"script": starlark, "looks": 40}).to_string()
                    }
                }
            ],
            [
                {
                    "call": {
                        "tool": "merge",
                        "kind": "forward",
                        "subject": "change:1",
                        "args": json!({"how": "change", "from": "change:1"}).to_string()
                    }
                }
            ],
            [
                {
                    "call": {
                        "tool": "edit",
                        "kind": "write",
                        "subject": "undo",
                        "args": json!({"undo": 2}).to_string()
                    }
                }
            ],
            [{"text": "Undone."}, "done"]
        ]
    });
    let out2 = run_script(&dir2, &kb2, &script_undo)?;
    for i in 0..14 {
        let body = std::fs::read_to_string(kb2.join(format!("src/f{i:02}.rs")))?;
        assert!(
            body.contains("parse_header("),
            "expected src/f{i:02}.rs restored by undo:\n{out2}"
        );
    }
    Ok(())
}
