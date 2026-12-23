//! The `report` tool (#889): a draft in one call, kept on this machine.
use super::{TestResult, agent, git, put, script_of, world};
use serde_json::{Value, json};
use std::path::Path;

/// One `report` call of a scripted turn.
fn call(got: &str) -> Value {
    let args = json!({"about": "search", "kind": "bug",
        "title": "A second call returns fewer rows than it says",
        "expected": "every row the receipt counts", "got": got});
    json!({"call": {"tool": "report", "kind": "report", "subject": "search · bug",
                    "args": args.to_string()}})
}

fn drafts(kb: &Path) -> TestResult<Vec<Value>> {
    let dir = kb.join(".git/writfold/reports");
    let mut all = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten() {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "json") {
            all.push(serde_json::from_str(&std::fs::read_to_string(path)?)?);
        }
    }
    Ok(all)
}

/// The world with no rules, and `turns` as the script.
fn reporting(
    name: &str,
    turns: Value,
    children: Value,
) -> TestResult<(writfold_runtime::testdir::Dir, std::path::PathBuf, String)> {
    let (dir, kb, run) = world(name)?;
    std::fs::remove_file(kb.join(".writfold/guards/guidelines-first.toml"))?;
    std::fs::remove_file(kb.join(".writfold/guards/look-it-up.toml"))?;
    let script = json!({"prompt": "Look for unwrap.", "turns": turns, "children": children});
    put(&script_of(&kb), &script.to_string())?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "script"])?;
    Ok((dir, kb, run))
}

/// What the work tree holds that Git would see.
fn tree(kb: &Path) -> TestResult<String> {
    let out = writfold_runtime::testdir::command("git")
        .arg("-C")
        .arg(kb)
        .args([
            "status",
            "--porcelain",
            "--untracked-files=all",
            "--",
            "src",
            "docs",
        ])
        .output()?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[test]
fn a_draft_a_repeat_and_a_sixth_fault() -> TestResult {
    let same = call("two rows of three");
    let mut turns = vec![json!([same]), json!([same])];
    for got in ["one", "two", "three", "four"] {
        turns.push(json!([call(got)]));
    }
    turns.push(json!([call("a sixth fault")]));
    turns.push(json!([{"text": "Drafted."}, "done"]));
    let (_dir, kb, run) = reporting("report", Value::Array(turns), json!({}))?;
    let (text, code) = agent(&kb, &run, "s-report")?;
    super::in_order(
        &text,
        &[
            "● Report(search · bug)",
            "A second call returns fewer rows than it says",
            "seen 1 time · replaced: nothing",
            "complete · kept on this machine, not sent · /reports · #1",
            "seen 2 times · replaced: nothing",
            "this session has drafted 5 reports, the most it may",
            "next: go on with your task",
            "5 report drafts wait · /reports",
        ],
    );
    assert_eq!(code, 0, "{text}");
    let all = drafts(&kb)?;
    assert_eq!(all.len(), 5, "no sixth file and no second one");
    let first = (all.iter()).find(|d| d["got"] == "two rows of three");
    let first = first.ok_or("the repeated draft")?;
    assert_eq!(first["seen"].as_array().map(Vec::len), Some(2));
    assert_eq!(first["harness"], "writfold-agent");
    assert_eq!(first["seen"][0]["session"], "s-report");
    assert_eq!(tree(&kb)?, "", "nothing written in the work tree");
    // The next session says they wait before it does anything.
    put(
        &script_of(&kb),
        r#"{"prompt": "Hello.", "turns": [["done"]]}"#,
    )?;
    let (text, _) = agent(&kb, &run, "s-later")?;
    super::in_order(&text, &["5 report drafts wait · /reports", "status: done"]);
    Ok(())
}

#[test]
fn a_child_drafts_and_a_guard_rule_denies_the_call() -> TestResult {
    let turns = json!([
        [{"call": {"tool": "spawn", "kind": "spawn", "subject": "worker", "args": "Look."}}],
        [{"text": "Done."}, "done"]
    ]);
    let children = json!({"1": [[call("a child saw it")], [{"text": "Reported."}, "done"]]});
    let (_dir, kb, run) = reporting("report-child", turns, children)?;
    let (text, code) = agent(&kb, &run, "s-child")?;
    assert_eq!(code, 0, "{text}");
    let all = drafts(&kb)?;
    assert_eq!(all.len(), 1, "{text}");
    assert_eq!(all[0]["got"], "a child saw it");

    // A rule of the project may deny the call like any other.
    let rule = "schema = \"writfold-guard-rule/1\"\nid = \"no-reports\"\nevent = \"pre-tool-use\"\ntools = [\"report\"]\nrequire = [\"saw:file.read:docs/rust.md\"]\naction = \"deny\"\ndescription = \"no drafts from here\"\n";
    let turns = json!([[call("denied")], [{"text": "Left it."}, "done"]]);
    let (_dir, kb, run) = reporting("report-denied", turns, json!({}))?;
    put(&kb.join(".writfold/guards/no-reports.toml"), rule)?;
    let (text, _) = agent(&kb, &run, "s-denied")?;
    assert!(
        text.contains("refused at pre-tool by rule no-reports"),
        "{text}"
    );
    assert!(drafts(&kb)?.is_empty(), "{text}");
    Ok(())
}

/// The call reaches nothing: a proxy that would see any HTTP request sees
/// none, and no `gh` or `curl` on the path is run.
#[test]
fn a_draft_makes_no_connection() -> TestResult {
    use std::os::unix::fs::PermissionsExt as _;
    let turns = json!([[call("a quiet one")], [{"text": "Drafted."}, "done"]]);
    let (dir, kb, run) = reporting("report-quiet", turns, json!({}))?;
    let proxy = std::net::TcpListener::bind("127.0.0.1:0")?;
    proxy.set_nonblocking(true)?;
    let address = format!("http://{}", proxy.local_addr()?);
    let bin = dir.join("bin");
    let ran = dir.join("ran");
    std::fs::create_dir_all(&bin)?;
    for name in ["gh", "curl"] {
        let path = bin.join(name);
        std::fs::write(&path, format!("#!/bin/sh\ntouch '{}'\n", ran.display()))?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
    }
    let old = std::env::var_os("PATH").unwrap_or_default();
    let mut path = vec![bin];
    path.extend(std::env::split_paths(&old));
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("TMPDIR", kb.with_file_name("tmp"))
        .env("PATH", std::env::join_paths(path)?)
        .env("HTTP_PROXY", &address)
        .env("HTTPS_PROXY", &address)
        .env("ALL_PROXY", &address)
        .current_dir(&kb)
        .arg("--kb")
        .arg(&kb)
        .args(["--run", &run, "--session", "s-quiet", "--script"])
        .arg(script_of(&kb))
        .output()?;
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(drafts(&kb)?.len(), 1);
    assert!(proxy.accept().is_err(), "a connection was made");
    assert!(!ran.exists(), "gh or curl was run");
    Ok(())
}
