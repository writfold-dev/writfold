//! A file a shell command wrote where a write rule applies (#748, #767):
//! the harness's own attribution is reported as the hook site reports it,
//! and the same file under both hosts gives the same ledger line and the
//! same guard log entry.
use super::*;
use serde_json::json;

const WRITES: &str = "schema = \"writfold-guard-rule/1\"\nid = \"source-edits-need-a-run\"\nevent = \"pre-tool-use\"\nkinds = [\"write\"]\npaths = [\"src/**\"]\nrequire = [\"run.current\"]\naction = \"deny\"\n";

fn ruled(name: &str) -> TestResult<(writfold_runtime::testdir::Dir, PathBuf)> {
    let (dir, at) = kb(name)?;
    std::fs::write(
        at.join(".writfold/guards/source-edits-need-a-run.toml"),
        WRITES,
    )?;
    Ok((dir, at))
}

fn tree_lines(at: &Path) -> Vec<Value> {
    lines_of(&at.join(".git/writfold/sessions/s1.jsonl"))
        .into_iter()
        .filter(|l| l["found"] == "tree")
        .collect()
}

fn after_entries(at: &Path) -> Vec<Value> {
    lines_of(&at.join(".git/writfold/guard-log.jsonl"))
        .into_iter()
        .filter(|l| l["event"] == "after")
        .collect()
}

fn lines_of(file: &Path) -> Vec<Value> {
    std::fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// The native harness runs `sed -i` over `src/a.rs`.
fn native(at: &Path, wrote: Option<Vec<PathBuf>>) -> TestResult {
    let mut policy = CorePolicy::open(at, at, "s1", None)?;
    let run = call(1, "run", Kind::Shell, "sed -i s/a/b/ src/a.rs");
    assert_eq!(
        ask(&mut policy, Site::PreTool, &run).decision,
        Decision::Pass
    );
    std::fs::write(at.join("src/a.rs"), "fn b() {}\n")?;
    // What `run` attributes at its end, as `Run::attributed` leaves it.
    policy.seen.shell_ended(run.id, wrote);
    returned(&mut policy, &run, Coverage::Unknown);
    Ok(())
}

/// The same command under Claude Code's hooks.
fn hooked(at: &Path) -> TestResult {
    let env = HookEnv {
        kb: Some(at.to_path_buf()),
        cwd: at.to_path_buf(),
        now: None,
        home: None,
    };
    let event = |name: &str| {
        json!({"session_id": "s1", "cwd": at.display().to_string(), "hook_event_name": name,
            "tool_name": "Bash", "tool_use_id": "c1",
            "tool_input": {"command": "sed -i s/a/b/ src/a.rs"}})
        .to_string()
    };
    writfold_kb::hook::run("pre-tool-use", &event("PreToolUse"), &env);
    std::fs::write(at.join("src/a.rs"), "fn b() {}\n")?;
    writfold_kb::hook::run("post-tool-use", &event("PostToolUse"), &env);
    Ok(())
}

/// What both hosts must agree on: the file, the rule, what it owed.
fn same(v: &Value, keys: &[&str]) -> Value {
    Value::Object(
        keys.iter()
            .map(|k| ((*k).to_owned(), v[*k].clone()))
            .collect(),
    )
}

#[test]
fn a_file_a_command_wrote_is_reported_and_judged_like_an_audit_rule() -> TestResult {
    let (_dir, at) = ruled("native-after")?;
    native(&at, Some(vec![at.join("src/a.rs")]))?;
    let found = tree_lines(&at);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0]["kind"], "file.write");
    assert_eq!(found[0]["path"], "src/a.rs");
    assert_eq!(found[0]["via"], VIA);
    let log = after_entries(&at);
    assert_eq!(log.len(), 1, "{log:?}");
    assert_eq!(
        (&log[0]["decided"], &log[0]["effect"]),
        (&json!("deny"), &json!("pass"))
    );
    assert_eq!(log[0]["paths"], 1);
    Ok(())
}

#[test]
fn a_command_whose_changes_were_not_attributed_is_unknown_not_clean() -> TestResult {
    let (_dir, at) = ruled("native-unknown")?;
    native(&at, None)?;
    assert!(tree_lines(&at).is_empty());
    let log = after_entries(&at);
    assert_eq!(log.len(), 1, "{log:?}");
    assert_eq!(log[0]["paths"], Value::Null);
    assert_eq!(log[0]["decided"], "unknown");
    Ok(())
}

#[test]
fn a_write_outside_the_rule_s_paths_is_not_reported() -> TestResult {
    let (_dir, at) = ruled("native-outside")?;
    std::fs::create_dir_all(at.join("docs"))?;
    std::fs::write(at.join("docs/a.md"), "x\n")?;
    native(&at, Some(vec![at.join("docs/a.md")]))?;
    assert!(tree_lines(&at).is_empty() && after_entries(&at).is_empty());
    Ok(())
}

#[test]
fn both_hosts_report_the_same_file_the_same_way() -> TestResult {
    let (_one, native_kb) = ruled("both-native")?;
    let (_two, hook_kb) = ruled("both-hook")?;
    native(&native_kb, Some(vec![native_kb.join("src/a.rs")]))?;
    hooked(&hook_kb)?;
    let (a, b) = (tree_lines(&native_kb), tree_lines(&hook_kb));
    let line = ["kind", "found", "path", "actor", "actor_type"];
    assert_eq!(a.len(), 1);
    assert_eq!(same(&a[0], &line), same(&b[0], &line));
    let (a, b) = (after_entries(&native_kb), after_entries(&hook_kb));
    let entry = [
        "rule", "mode", "found", "paths", "first", "decided", "effect", "owes",
    ];
    assert_eq!(a.len(), 1);
    assert_eq!(same(&a[0], &entry), same(&b[0], &entry));
    Ok(())
}
