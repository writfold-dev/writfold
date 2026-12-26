//! `sites.whole` (#745, RFC 2026-12-19-sites-whole) at the stop site: a
//! session with a hole is blocked with the hole named, at most `limit`
//! times; a whole session passes; marks with no session-start mark are
//! unmet; a torn marks file and a session that left no mark are unknown;
//! the word is read for the session named, and a hole is not repaired by
//! what follows.
mod support;

use serde_json::{Value, json};
use support::{NOW, TestResult, World, ready};
use writfold_kb::hook::{HookEnv, run};

const RULE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"whole\"\nevent = \"stop\"\nrequire = [\"sites.whole\"]\naction = \"block\"\nlimit = 2\ndescription = \"a session in which a guard did not run says so\"\n";

fn ruled() -> TestResult<World> {
    let w = ready()?;
    let path = w.kb.join(".writfold/guards/whole.toml");
    std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
    std::fs::write(path, RULE)?;
    Ok(w)
}

fn marks(w: &World, session: &str, text: &str) -> TestResult {
    let path = w.kb.join(format!(".git/writfold/seen/{session}.seen"));
    std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
    std::fs::write(path, text)?;
    Ok(())
}

fn stop(w: &World, session: &str, active: bool) -> Value {
    let env = HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    };
    let e = json!({"session_id": session, "cwd": w.code.display().to_string(),
        "hook_event_name": "Stop", "stop_hook_active": active,
        "last_assistant_message": "done"});
    let out = run("stop", &e.to_string(), &env);
    serde_json::from_str(&out.stdout).unwrap_or(Value::Null)
}

fn reason(v: &Value) -> &str {
    v["reason"].as_str().unwrap_or("")
}

#[test]
fn a_hole_blocks_the_stop_names_it_and_is_bounded() -> TestResult {
    let w = ruled()?;
    // A `post` and no `pre`: the call was never judged.
    marks(&w, "s1", "site session-start\npost Bash\n")?;
    let first = stop(&w, "s1", false);
    assert_eq!(first["decision"], "block", "{first}");
    let why = reason(&first);
    assert!(
        why.contains("not whole") && why.contains("pre Bash"),
        "{why}"
    );
    assert!(why.contains("next: writfold kb guard selftest"), "{why}");
    assert!(why.contains("a new session starts whole"), "{why}");
    let second = stop(&w, "s1", true);
    assert_eq!(second["decision"], "block", "{second}");
    let third = stop(&w, "s1", true);
    assert!(third["decision"].is_null(), "limit 2 is spent: {third}");
    Ok(())
}

#[test]
fn a_whole_session_passes() -> TestResult {
    let w = ruled()?;
    marks(&w, "s1", "site session-start\npre Bash pass\npost Bash\n")?;
    let out = stop(&w, "s1", false);
    assert!(out["decision"].is_null(), "{out}");
    Ok(())
}

#[test]
fn marks_with_no_start_mark_are_unmet() -> TestResult {
    let w = ruled()?;
    marks(&w, "s1", "pre Bash pass\npost Bash\n")?;
    let out = stop(&w, "s1", false);
    assert_eq!(out["decision"], "block", "{out}");
    assert!(reason(&out).contains("session-start"), "{out}");
    Ok(())
}

#[test]
fn a_torn_marks_file_is_unknown_and_takes_the_action() -> TestResult {
    let w = ruled()?;
    marks(&w, "s1", "site session-start\npre Bash pass\npo")?;
    let out = stop(&w, "s1", false);
    assert_eq!(out["decision"], "block", "{out}");
    assert!(reason(&out).contains("could not be read whole"), "{out}");
    Ok(())
}

#[test]
fn a_selftest_that_passes_afterwards_does_not_repair_a_hole() -> TestResult {
    let w = ruled()?;
    marks(
        &w,
        "s1",
        "site session-start\npost Bash\nsite selftest whole\n",
    )?;
    let out = stop(&w, "s1", false);
    assert_eq!(out["decision"], "block", "{out}");
    Ok(())
}

#[test]
fn a_binding_names_its_shell_marker_and_lint_checks_it() -> TestResult {
    use writfold_kb::guard::binding;
    let text = "schema = \"writfold-harness/1\"\nid = \"other\"\nsession = \"sessionId\"\nreports = [\"shell\"]\n";
    let good = format!("{text}shell_marker = \"OTHER_HOST\"\n");
    let bad = format!("{text}shell_marker = \"not a name\"\n");
    let marker = |t: &str| {
        binding::check(t, "other", ".writfold/harness/other.toml")
            .ok()
            .and_then(|b| b.shell_marker)
    };
    assert_eq!(marker(&good).as_deref(), Some("OTHER_HOST"));
    assert!(binding::check(&bad, "other", ".writfold/harness/other.toml").is_err());
    assert_eq!(marker(text), None);
    assert_eq!(
        binding::Binding::claude_code().shell_marker.as_deref(),
        Some("CLAUDECODE")
    );
    let w = ready()?;
    let path = w.kb.join(".writfold/harness/other.toml");
    std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
    std::fs::write(path, good)?;
    let (all, unread) = binding::markers(&w.kb);
    assert!(unread.is_empty(), "{unread:?}");
    assert_eq!(all, ["CLAUDECODE", "OTHER_HOST"]);
    Ok(())
}
