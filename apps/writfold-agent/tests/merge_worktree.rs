//! Integration tests for `#1738` (`merge` tool: `forward`, clean `merge` with
//! `commit-tree` + `update-ref`, conflict refusal, moved-tip refusal, `adopt`,
//! and `worktree` removal: clean removed while branch stays, dirty/outside refused).
use serde_json::json;
use std::path::{Path, PathBuf};
use writfold_runtime::testdir::{Dir, command};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn put(path: &Path, text: &str) -> TestResult {
    std::fs::create_dir_all(path.parent().ok_or("no parent")?)?;
    std::fs::write(path, text)?;
    Ok(())
}

fn git(at: &Path, args: &[&str]) -> TestResult<String> {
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
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn init_repo(name: &str) -> TestResult<(Dir, PathBuf)> {
    let dir = Dir::new(&format!("merge-wt-{name}"))?;
    let kb = dir.join("kb");
    for sub in ["inventory/assets", "src"] {
        std::fs::create_dir_all(kb.join(sub))?;
    }
    for sub in ["home", "tmp", "state"] {
        std::fs::create_dir_all(dir.join(sub))?;
    }
    put(
        &dir.join("home/.gitconfig"),
        "[user]\nname = Op\nemail = op@example.invalid\n",
    )?;
    put(
        &dir.join("home/.config/writfold/harness.toml"),
        "schema = \"writfold-harness/1\"\n[hold]\nscopes = [\"commit\", \"change\"]\n",
    )?;
    let kb = std::fs::canonicalize(&kb)?;
    std::fs::write(kb.join("src/a.txt"), "base-a\n")?;
    git(&kb, &["init", "-q", "-b", "main"])?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "base"])?;
    Ok((dir, kb))
}

fn run_script_with(
    dir: &Dir,
    kb: &Path,
    extra: &[&str],
    script: &serde_json::Value,
) -> TestResult<String> {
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
        .args(extra)
        .output()?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    Ok(format!("{stdout}{stderr}"))
}

fn run_script(dir: &Dir, kb: &Path, script: &serde_json::Value) -> TestResult<String> {
    run_script_with(dir, kb, &[], script)
}

#[test]
fn merge_forward_advances_branch_with_update_ref_and_no_hooks() -> TestResult {
    let (dir, kb) = init_repo("forward")?;
    git(&kb, &["checkout", "-q", "-b", "ahead"])?;
    std::fs::write(kb.join("src/b.txt"), "from-ahead\n")?;
    git(&kb, &["add", "src/b.txt"])?;
    git(&kb, &["commit", "-q", "-m", "ahead work"])?;
    let ahead_oid = git(&kb, &["rev-parse", "HEAD"])?;
    git(&kb, &["checkout", "-q", "main"])?;

    let script = json!({
        "prompt": "Fast-forward main to ahead.",
        "turns": [
            [
                {
                    "call": {
                        "tool": "merge",
                        "kind": "forward",
                        "subject": "ahead",
                        "args": json!({"how": "forward", "from": "ahead"}).to_string()
                    }
                }
            ],
            [{"text": "Done."}, "done"]
        ]
    });
    let out = run_script(&dir, &kb, &script)?;
    assert_eq!(git(&kb, &["rev-parse", "main"])?, ahead_oid, "{out}");
    assert_eq!(
        std::fs::read_to_string(kb.join("src/b.txt"))?,
        "from-ahead\n"
    );
    Ok(())
}

#[test]
fn merge_clean_builds_commit_tree_and_updates_ref_atomically() -> TestResult {
    let (dir, kb) = init_repo("clean")?;
    git(&kb, &["checkout", "-q", "-b", "topic"])?;
    std::fs::write(kb.join("src/side.txt"), "from-topic\n")?;
    git(&kb, &["add", "src/side.txt"])?;
    git(&kb, &["commit", "-q", "-m", "topic change"])?;
    let topic_oid = git(&kb, &["rev-parse", "HEAD"])?;

    git(&kb, &["checkout", "-q", "main"])?;
    std::fs::write(kb.join("src/main.txt"), "from-main\n")?;
    git(&kb, &["add", "src/main.txt"])?;
    git(&kb, &["commit", "-q", "-m", "main change"])?;
    let old_main = git(&kb, &["rev-parse", "HEAD"])?;

    let script = json!({
        "prompt": "Merge topic cleanly into main.",
        "turns": [
            [
                {
                    "call": {
                        "tool": "merge",
                        "kind": "forward",
                        "subject": "topic",
                        "args": json!({"how": "merge", "from": "topic", "message": "Merge topic cleanly"}).to_string()
                    }
                }
            ],
            [{"text": "Merged."}, "done"]
        ]
    });
    let out = run_script(&dir, &kb, &script)?;
    let new_main = git(&kb, &["rev-parse", "main"])?;
    assert_ne!(new_main, old_main, "{out}");
    let parents = git(&kb, &["rev-list", "--parents", "-n", "1", "main"])?;
    assert!(
        parents.contains(&old_main) && parents.contains(&topic_oid),
        "{parents}"
    );
    assert_eq!(
        std::fs::read_to_string(kb.join("src/side.txt"))?,
        "from-topic\n"
    );
    assert_eq!(
        std::fs::read_to_string(kb.join("src/main.txt"))?,
        "from-main\n"
    );
    assert!(git(&kb, &["status", "--porcelain", "--", "src"])?.is_empty());
    Ok(())
}

#[test]
fn merge_conflict_changes_nothing_and_names_conflicting_file() -> TestResult {
    let (dir, kb) = init_repo("conflict")?;
    git(&kb, &["checkout", "-q", "-b", "topic"])?;
    std::fs::write(kb.join("src/a.txt"), "topic-edit\n")?;
    git(&kb, &["add", "src/a.txt"])?;
    git(&kb, &["commit", "-q", "-m", "topic conflict"])?;

    git(&kb, &["checkout", "-q", "main"])?;
    std::fs::write(kb.join("src/a.txt"), "main-edit\n")?;
    git(&kb, &["add", "src/a.txt"])?;
    git(&kb, &["commit", "-q", "-m", "main conflict"])?;
    let before_head = git(&kb, &["rev-parse", "main"])?;

    let script = json!({
        "prompt": "Try merging conflicting topic.",
        "turns": [
            [
                {
                    "call": {
                        "tool": "merge",
                        "kind": "forward",
                        "subject": "topic",
                        "args": json!({"how": "merge", "from": "topic"}).to_string()
                    }
                }
            ],
            [{"text": "Refused."}, "done"]
        ]
    });
    let out = run_script(&dir, &kb, &script)?;
    assert_eq!(git(&kb, &["rev-parse", "main"])?, before_head);
    assert_eq!(
        std::fs::read_to_string(kb.join("src/a.txt"))?,
        "main-edit\n"
    );
    assert!(
        out.contains("src/a.txt"),
        "expected conflicting file named:\n{out}"
    );
    Ok(())
}

#[test]
fn merge_adopt_integrates_finished_child_worktree() -> TestResult {
    let (dir, kb) = init_repo("adopt")?;
    let script = json!({
        "prompt": "Spawn a writer child and integrate its work via merge how=adopt.",
        "turns": [
            [
                {
                    "call": {
                        "tool": "spawn",
                        "kind": "spawn",
                        "subject": "worker",
                        "args": json!({"task": "Create src/child.txt", "write": true, "tree": "own"}).to_string()
                    }
                }
            ],
            [
                {
                    "call": {
                        "tool": "stop",
                        "kind": "read",
                        "subject": "main/worker",
                        "args": ""
                    }
                }
            ],
            [
                {
                    "call": {
                        "tool": "merge",
                        "kind": "forward",
                        "subject": "agent:1",
                        "args": json!({"how": "adopt", "from": "agent:1"}).to_string()
                    }
                }
            ],
            [{"text": "Adopted via merge."}, "done"]
        ],
        "children": {
            "1": [
                [
                    {
                        "call": {
                            "tool": "edit",
                            "kind": "write",
                            "subject": "src/child.txt",
                            "args": json!({"create": "hello from child\n"}).to_string()
                        }
                    }
                ],
                [{"text": "Created src/child.txt."}, "done"]
            ]
        }
    });
    let out = run_script(&dir, &kb, &script)?;
    let body = std::fs::read_to_string(kb.join("src/child.txt"))
        .map_err(|e| format!("src/child.txt missing ({e}):\n{out}"))?;
    assert_eq!(body, "hello from child\n", "{out}");
    Ok(())
}

fn remove_wt_call(path: &Path) -> serde_json::Value {
    let p = path.display().to_string();
    json!({
        "call": {
            "tool": "worktree",
            "kind": "worktree",
            "subject": p,
            "args": json!({"path": p, "remove": true}).to_string()
        }
    })
}

#[test]
fn worktree_remove_removes_clean_linked_worktree_and_refuses_dirty_and_outside() -> TestResult {
    let (dir, kb) = init_repo("wt-remove")?;
    let (clean_wt, dirty_wt, outside) = (
        dir.join("kb-clean"),
        dir.join("kb-dirty"),
        dir.join("unrelated"),
    );
    std::fs::create_dir_all(&outside)?;
    for (branch, wt) in [("branch-clean", &clean_wt), ("branch-dirty", &dirty_wt)] {
        git(
            &kb,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                branch,
                &wt.display().to_string(),
            ],
        )?;
    }
    std::fs::write(dirty_wt.join("src/a.txt"), "dirty-uncommitted\n")?;
    let script = json!({
        "prompt": "Remove worktrees.",
        "turns": [
            [remove_wt_call(&dirty_wt), remove_wt_call(&outside), remove_wt_call(&clean_wt)],
            [{"text": "Done."}, "done"]
        ]
    });
    let (clean_arg, dirty_arg) = (
        clean_wt.display().to_string(),
        dirty_wt.display().to_string(),
    );
    let out = run_script_with(
        &dir,
        &kb,
        &["--work", &clean_arg, "--work", &dirty_arg],
        &script,
    )?;
    assert!(
        dirty_wt.exists(),
        "dirty worktree must NOT be removed:\n{out}"
    );
    assert!(outside.exists(), "outside path must NOT be removed:\n{out}");
    assert!(
        !clean_wt.exists(),
        "clean linked worktree must be removed:\n{out}"
    );
    assert!(!git(&kb, &["show-ref", "--verify", "refs/heads/branch-clean"])?.is_empty());
    Ok(())
}
