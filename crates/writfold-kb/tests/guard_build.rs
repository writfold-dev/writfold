//! A guard rule and the build of the index (#1226). The guard's hooks
//! build no index and wait half a second at most for a process that
//! builds one. A rule that needs a fact of the KB then cannot read it,
//! and an unread fact takes the rule's own action: the call is neither
//! let through in silence nor kept until the hook's timeout, which would
//! let it through as well.
mod support;

use serde_json::{Value, json};
use std::time::{Duration, Instant};
use support::index::{dir, index_files};
use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::hook::{HookEnv, run};
use writfold_kb::index::lock::{self, Wait};
use writfold_kb::index::place::Place;
use writfold_kb::workspace::discover;

const COMMIT: &str = "schema = \"writfold-guard-rule/1\"\nid = \"commit\"\nevent = \"pre-tool-use\"\ncommands = [\"git commit\"]\nrequire = [\"run.current\"]\naction = \"deny\"\ndescription = \"commit only in a run\"\n";

fn rule(w: &World, text: &str) -> TestResult {
    let file = w.kb.join(".writfold/guards/commit.toml");
    std::fs::create_dir_all(file.parent().ok_or("no parent")?)?;
    std::fs::write(file, text)?;
    Ok(())
}

/// The decision and its reason for a `git commit` in the code repository.
fn commit(w: &World) -> TestResult<(String, String)> {
    let input = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": "PreToolUse", "tool_name": "Bash",
        "tool_input": {"command": "git commit -m x"}});
    let env = HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.base.clone(),
        now: Some(NOW),
    };
    let out = run("pre-tool-use", &input.to_string(), &env);
    let value: Value = serde_json::from_str(&out.stdout)
        .map_err(|e| format!("the call was let through in silence ({e}): {out:?}"))?;
    let specific = &value["hookSpecificOutput"];
    let text = |key: &str| {
        specific[key]
            .as_str()
            .map(str::to_owned)
            .ok_or(key.to_owned())
    };
    Ok((
        text("permissionDecision")?,
        text("permissionDecisionReason")?,
    ))
}

#[test]
fn a_rule_that_cannot_read_its_facts_takes_its_action_and_does_not_wait() -> TestResult {
    let w = world(&[])?;
    std::fs::create_dir_all(dir(&w))?;
    rule(&w, COMMIT)?;
    let ws = discover(None, &w.kb)?;
    let place = Place::of(ws.repo.as_ref().ok_or("no repository")?)?;
    // No index, and nobody builds one.
    let (decision, reason) = commit(&w)?;
    assert_eq!(decision, "deny", "{reason}");
    assert!(
        reason.contains("cannot read the KB (index: there is none yet")
            && reason.contains("`writfold kb brief` builds it"),
        "{reason}"
    );
    assert_eq!(index_files(&w)?, Vec::<String>::new(), "the guard built");
    // Another process builds it: half a second, not the builder's time.
    let Wait::Held(held) =
        lock::acquire(&place.build_lock(), "rebuild", Duration::ZERO, &|| false)?
    else {
        return Err("the build lock is not free".into());
    };
    let started = Instant::now();
    let (decision, reason) = commit(&w)?;
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(decision, "deny", "{reason}");
    let by = format!(
        "cannot read the KB (index: being built by another process: pid {} (rebuild, ",
        std::process::id()
    );
    assert!(reason.contains(&by), "{reason}");
    // The rule's own action: a rule that asks, asks.
    rule(&w, &COMMIT.replace("\"deny\"", "\"ask\""))?;
    let (decision, reason) = commit(&w)?;
    assert_eq!(decision, "ask", "{reason}");
    assert!(reason.contains(&by), "{reason}");
    assert_eq!(index_files(&w)?, Vec::<String>::new(), "the guard built");
    drop(held);
    // With an index the rule is judged on the fact itself.
    rule(&w, COMMIT)?;
    let (text, exit) = w.run(&w.request(Verb::IndexStatus))?;
    assert_eq!(exit, 0, "{text}");
    let (decision, reason) = commit(&w)?;
    assert_eq!(decision, "deny", "{reason}");
    assert!(!reason.contains("cannot read the KB"), "{reason}");
    Ok(())
}
