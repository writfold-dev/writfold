//! `kb.published` (#243): what this clone holds that is on no other
//! machine, from local refs only. Session start names it after the behind
//! line; a stop rule on `kb.published` blocks until it is pushed; an
//! upstream that cannot be read says nothing at start and "cannot tell" in
//! the rule. The fact is the proved `published_fact`.
mod support;

use serde_json::{Value, json};
use std::path::Path;
use support::{NOW, TestResult, World, git, indexed, world};
use writfold_kb::hook::{HookEnv, HookOutput, run};

const RULE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"publish\"\nevent = \"stop\"\nrequire = [\"kb.published\"]\naction = \"block\"\nlimit = 5\n";

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

fn env(w: &World) -> HookEnv {
    HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.base.clone(),
        now: Some(NOW + 3600),
    }
}

fn start(w: &World) -> String {
    let input = json!({"session_id": "s-new", "hook_event_name": "SessionStart",
                       "source": "startup", "cwd": w.code});
    run("session-start", &input.to_string(), &env(w)).stdout
}

fn stop(w: &World) -> TestResult<Option<String>> {
    let input = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": "Stop", "stop_hook_active": false,
        "last_assistant_message": "Done."});
    let out: HookOutput = run("stop", &input.to_string(), &env(w));
    if out.stdout.is_empty() {
        return Ok(None);
    }
    let value: Value = serde_json::from_str(&out.stdout)?;
    Ok((value["decision"] == "block")
        .then(|| value["reason"].as_str().map(str::to_owned))
        .flatten())
}

fn commit(w: &World, message: &str) -> TestResult {
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-q", "-m", message])?;
    Ok(())
}

/// A bare `origin` the KB's branch tracks, in step with it.
fn origin(w: &World) -> TestResult {
    let bare = w.base.join("origin.git");
    git(&w.base, &["clone", "-q", "--bare", "kb", "origin.git"])?;
    git(
        &w.kb,
        &["remote", "add", "origin", &bare.display().to_string()],
    )?;
    git(&w.kb, &["fetch", "-q", "origin"])?;
    git(&w.kb, &["branch", "-q", "--set-upstream-to=origin/main"])?;
    Ok(())
}

#[test]
fn a_stop_rule_blocks_until_the_kb_is_pushed() -> TestResult {
    let w = world(&[])?;
    indexed(&w)?;
    put(&w.kb.join(".writfold/guards/publish.toml"), RULE)?;
    commit(&w, "publish rule")?;
    origin(&w)?;
    assert_eq!(stop(&w)?, None, "a published clone passes");
    assert!(
        !start(&w).contains("on this machine only"),
        "nothing to say when published"
    );

    put(&w.kb.join("notes/x.md"), "# Note\n")?;
    let reason = stop(&w)?.ok_or("an uncommitted file blocks")?;
    assert!(
        reason.contains("KB has 1 uncommitted file; commit and push them"),
        "{reason}"
    );
    assert!(start(&w).contains(
        "KB has 1 uncommitted file; they exist on this machine only until you commit and push."
    ));

    commit(&w, "note")?;
    let reason = stop(&w)?.ok_or("a commit ahead blocks")?;
    assert!(
        reason.contains("KB has 1 commit not on origin/main"),
        "{reason}"
    );

    git(&w.kb, &["push", "-q", "origin", "main"])?;
    assert_eq!(stop(&w)?, None, "pushed: the rule passes");
    assert!(!start(&w).contains("on this machine only"));
    Ok(())
}

#[test]
fn no_upstream_and_an_unreadable_branch() -> TestResult {
    let w = world(&[])?;
    indexed(&w)?;
    put(&w.kb.join(".writfold/guards/publish.toml"), RULE)?;
    commit(&w, "publish rule")?;
    // No remote at all: nothing at start, but the rule still refuses.
    assert!(!start(&w).contains("tracks no upstream"));
    let reason = stop(&w)?.ok_or("no upstream blocks")?;
    assert!(
        reason.contains("tracks no upstream; push it (git push -u)"),
        "{reason}"
    );
    // A remote the branch does not track: the line speaks.
    let bare = w.base.join("origin.git");
    git(&w.base, &["clone", "-q", "--bare", "kb", "origin.git"])?;
    git(
        &w.kb,
        &["remote", "add", "origin", &bare.display().to_string()],
    )?;
    assert!(start(&w).contains("KB branch tracks no upstream"));
    // Detached HEAD: cannot tell, so nothing is said and the rule's action stands.
    git(&w.kb, &["checkout", "-q", "--detach"])?;
    assert!(!start(&w).contains("on this machine only"));
    let reason = stop(&w)?.ok_or("cannot tell is not a pass")?;
    assert!(reason.contains("cannot tell"), "{reason}");
    Ok(())
}
