//! A file a shell call wrote where a write rule applies (#748, RFC
//! 2026-12-19-shell-written-files): the `pre-tool-use` site takes the
//! tree's state before a shell call, the site that reports the call's end
//! takes it again, and each changed file a write rule takes, that no edit
//! tool wrote meanwhile, is reported: a ledger line, a guard log entry and
//! a stderr line. The call is never refused.
mod support;

use serde_json::{Value, json};
use std::path::Path;
use support::{NOW, TestResult, World, world};
use writfold_kb::hook::{HookEnv, HookOutput, run};

const RULE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"source-edits-need-a-run\"\nevent = \"pre-tool-use\"\nkinds = [\"write\"]\npaths = [\"src/**\"]\nrequire = [\"run.current\", \"saw:skill:rust\"]\naction = \"deny\"\n";

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

fn ruled(rule: &str) -> TestResult<World> {
    let w = world(&[])?;
    put(
        &w.kb.join(".writfold/guards/source-edits-need-a-run.toml"),
        rule,
    )?;
    Ok(w)
}

fn env(w: &World) -> HookEnv {
    HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    }
}

/// One hook event of the session `s1`, by `actor` (`None`: the main agent).
fn fire(
    w: &World,
    (event, name): (&str, &str),
    call: &str,
    tool: &str,
    actor: Option<&str>,
) -> HookOutput {
    let input = match tool {
        "Edit" => json!({"file_path": w.code.join("src/batch.rs").display().to_string()}),
        _ => json!({"command": "sed -i s/a/b/ src/batch.rs"}),
    };
    let mut e = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": name, "tool_name": tool, "tool_input": input, "tool_use_id": call});
    if let Some(kind) = actor {
        e["agent_id"] = "a1f3".into();
        e["agent_type"] = kind.into();
    }
    run(event, &e.to_string(), &env(w))
}

fn pre(w: &World, call: &str) -> HookOutput {
    fire(w, ("pre-tool-use", "PreToolUse"), call, "Bash", None)
}

fn post(w: &World, call: &str) -> HookOutput {
    fire(w, ("post-tool-use", "PostToolUse"), call, "Bash", None)
}

fn lines(w: &World, file: &str) -> Vec<Value> {
    std::fs::read_to_string(w.kb.join(".git/writfold").join(file))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

fn reported(w: &World) -> Vec<Value> {
    lines(w, "guard-log.jsonl")
        .into_iter()
        .filter(|e| e["event"] == "after")
        .collect()
}

fn tree_lines(w: &World) -> Vec<Value> {
    lines(w, "sessions/s1.jsonl")
        .into_iter()
        .filter(|e| e["found"] == "tree")
        .collect()
}

fn states(w: &World) -> usize {
    std::fs::read_dir(w.kb.join(".git/writfold/trees/s1")).map_or(0, |d| d.count())
}

#[test]
fn a_rewritten_file_is_reported_judged_and_never_refused() -> TestResult {
    let w = ruled(RULE)?;
    let before = pre(&w, "c1");
    assert!(before.stdout.is_empty(), "{}", before.stdout);
    assert_eq!(states(&w), 1);
    put(&w.code.join("src/batch.rs"), "// sed -i\n")?;
    let out = post(&w, "c1");
    assert!(out.stdout.is_empty(), "nothing is added to the context");
    assert!(
        out.stderr.contains(
            "source-edits-need-a-run did not judge 1 file a shell call wrote (src/batch.rs)"
        ),
        "{}",
        out.stderr
    );
    assert!(out.stderr.contains("would have denied"), "{}", out.stderr);
    assert!(
        out.stderr.contains("Nothing was refused or reverted."),
        "{}",
        out.stderr
    );
    let log = reported(&w);
    assert_eq!(log.len(), 1, "{log:?}");
    assert_eq!(log[0]["rule"], "source-edits-need-a-run");
    assert_eq!(
        (&log[0]["found"], &log[0]["paths"]),
        (&json!("tree"), &json!(1))
    );
    assert_eq!(
        (&log[0]["decided"], &log[0]["effect"]),
        (&json!("deny"), &json!("pass"))
    );
    assert_eq!(log[0]["first"], "src/batch.rs");
    let line = tree_lines(&w);
    assert_eq!(line.len(), 1, "{line:?}");
    assert_eq!(
        (&line[0]["kind"], &line[0]["path"]),
        (&json!("file.write"), &json!("src/batch.rs"))
    );
    assert_eq!(line[0]["actor"], "main");
    assert_eq!(states(&w), 0, "the state is removed once reported");
    Ok(())
}

#[test]
fn a_new_file_a_child_and_a_failed_call_are_reported_too() -> TestResult {
    let w = ruled(RULE)?;
    fire(
        &w,
        ("pre-tool-use", "PreToolUse"),
        "c1",
        "Bash",
        Some("explorer"),
    );
    put(&w.code.join("src/new.rs"), "fn main() {}\n")?;
    let out = fire(
        &w,
        ("post-tool-use-failure", "PostToolUseFailure"),
        "c1",
        "Bash",
        Some("explorer"),
    );
    assert!(out.stderr.contains("src/new.rs"), "{}", out.stderr);
    let log = reported(&w);
    assert_eq!(log[0]["actor_type"], "explorer");
    assert_eq!(tree_lines(&w)[0]["actor_type"], "explorer");
    assert!(
        !lines(&w, "sessions/s1.jsonl")
            .iter()
            .any(|l| l["kind"] == "shell"),
        "a failed call writes no post-tool line of its own"
    );
    Ok(())
}

#[test]
fn a_write_outside_the_rules_paths_and_a_clean_call_report_nothing() -> TestResult {
    let w = ruled(RULE)?;
    pre(&w, "c1");
    put(&w.code.join("docs/a.md"), "notes\n")?;
    let out = post(&w, "c1");
    assert!(out.stderr.is_empty(), "{}", out.stderr);
    assert!(reported(&w).is_empty() && tree_lines(&w).is_empty());
    pre(&w, "c2");
    assert!(post(&w, "c2").stderr.is_empty());
    assert!(reported(&w).is_empty());
    Ok(())
}

#[test]
fn a_file_an_edit_tool_wrote_during_the_call_is_covered() -> TestResult {
    let w = ruled(RULE)?;
    pre(&w, "c1");
    put(&w.code.join("src/batch.rs"), "// by the edit tool\n")?;
    fire(&w, ("post-tool-use", "PostToolUse"), "e1", "Edit", None);
    put(&w.code.join("src/retry.rs"), "// by the shell\n")?;
    let out = post(&w, "c1");
    assert!(
        out.stderr.contains("src/retry.rs") && !out.stderr.contains("src/batch.rs"),
        "{}",
        out.stderr
    );
    let found = tree_lines(&w);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0]["path"], "src/retry.rs");
    Ok(())
}

#[test]
fn a_call_with_no_state_before_is_unknown_not_clean() -> TestResult {
    let w = ruled(RULE)?;
    let out = post(&w, "c1");
    assert!(
        out.stderr
            .contains("could not tell which files a shell call wrote"),
        "{}",
        out.stderr
    );
    let log = reported(&w);
    assert_eq!(log.len(), 1, "{log:?}");
    assert_eq!(log[0]["paths"], Value::Null);
    assert_eq!(log[0]["decided"], "unknown");
    assert!(tree_lines(&w).is_empty());
    Ok(())
}

#[test]
fn seventy_files_are_sixty_four_lines_and_one_that_counts_the_rest() -> TestResult {
    let w = ruled(RULE)?;
    pre(&w, "c1");
    for n in 0..70 {
        put(
            &w.code.join(format!("src/gen/f{n:02}.rs")),
            "// generated\n",
        )?;
    }
    let out = post(&w, "c1");
    assert!(
        out.stderr.contains("did not judge 70 files"),
        "{}",
        out.stderr
    );
    let found = tree_lines(&w);
    assert_eq!(found.len(), 65);
    assert_eq!(found[64]["more"], 6);
    assert_eq!(reported(&w)[0]["paths"], 70);
    Ok(())
}

#[test]
fn a_tree_line_counts_as_the_write_it_is_for_checkpoint_fresh() -> TestResult {
    let w = ruled(RULE)?;
    put(
        &w.kb.join(".writfold/guards/covered.toml"),
        "schema = \"writfold-guard-rule/1\"\nid = \"covered\"\nevent = \"stop\"\nrequire = [\"checkpoint.fresh\"]\naction = \"block\"\nlimit = 1\n",
    )?;
    let stop = |w: &World| {
        let input = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
            "hook_event_name": "Stop", "stop_hook_active": false, "last_assistant_message": "Done."});
        run("stop", &input.to_string(), &env(w)).stdout
    };
    pre(&w, "c1");
    put(&w.code.join("src/batch.rs"), "// sed -i\n")?;
    post(&w, "c1");
    // The write was found, not shown, and it is still a write with no
    // checkpoint after it.
    assert!(stop(&w).contains("block"), "{}", stop(&w));
    Ok(())
}

#[test]
fn a_kb_without_a_write_rule_with_paths_takes_no_state() -> TestResult {
    let w = ruled(&RULE.replace("paths = [\"src/**\"]\n", ""))?;
    pre(&w, "c1");
    assert_eq!(states(&w), 0);
    put(&w.code.join("src/batch.rs"), "// x\n")?;
    assert!(post(&w, "c1").stderr.is_empty());
    assert!(reported(&w).is_empty());
    Ok(())
}

fn current(w: &World) -> TestResult<writfold_kb::workspace::Workspace> {
    let mut ws = writfold_kb::workspace::discover(Some(&w.kb), &w.code)?;
    ws.seat.session = Some("s1".into());
    Ok(ws)
}

#[test]
fn guard_log_status_and_check_count_the_reports_and_exit_two() -> TestResult {
    use writfold_kb::Verb;
    use writfold_kb::guard::GuardVerb;
    let w = ruled(RULE)?;
    pre(&w, "c1");
    put(&w.code.join("src/batch.rs"), "// sed -i\n")?;
    post(&w, "c1");
    post(&w, "c2");
    let mut request = w.request(Verb::Guard(GuardVerb::Log {
        rule: None,
        since: None,
    }));
    request.cwd = w.code.clone();
    request.json = true;
    let log = writfold_kb::run(&request)?;
    assert_eq!(log.exit, 2, "{}", log.text);
    assert!(
        log.text
            .contains("unjudged-write=1 would-refuse=1 unknown=1"),
        "{}",
        log.text
    );
    // A report is no decision of the rule's own: the entries count apart.
    assert!(
        log.text.contains("\"entries\"") && !log.text.contains("\"would-deny\":1"),
        "{}",
        log.text
    );
    let mut status = w.request(Verb::Guard(GuardVerb::Status));
    status.cwd = w.code.clone();
    status.json = true;
    let out = writfold_kb::guard::status::execute(&current(&w)?, &status.place(), NOW + 3600)?;
    assert!(out.text.contains("!unjudged-write"), "{}", out.text);
    assert_eq!(out.exit, 2);
    let parts: Vec<(String, u8)> = writfold_kb::check::census(&current(&w)?, NOW + 3600)
        .into_iter()
        .filter_map(|p| p.outcome)
        .collect();
    assert!(
        parts
            .iter()
            .any(|(t, c)| t.contains("session s1: shell calls wrote files") && *c == 2),
        "{parts:?}"
    );
    Ok(())
}

#[test]
fn a_state_no_report_removed_is_unknown_and_an_old_one_is_removed() -> TestResult {
    let w = ruled(RULE)?;
    pre(&w, "c1");
    let state = w.kb.join(".git/writfold/trees/s1/c1.json");
    assert!(state.exists());
    // The state's age is its file's own time, so the clock here is real.
    let real = i64::try_from(std::time::UNIX_EPOCH.elapsed()?.as_secs())?;
    let hours = |h: i64| real + h * 3600;
    let left = |at: i64| -> TestResult<Vec<(String, u8)>> {
        Ok(writfold_kb::check::census(&current(&w)?, at)
            .into_iter()
            .filter_map(|p| p.outcome)
            .filter(|(t, _)| t.contains("tree state"))
            .collect())
    };
    assert!(
        left(hours(0))?.is_empty(),
        "a call still running is no leftover"
    );
    let stale = left(hours(3))?;
    assert!(
        stale
            .iter()
            .any(|(t, c)| t.contains("left a tree state") && *c == 2),
        "{stale:?}"
    );
    left(hours(15 * 24))?;
    assert!(!state.exists(), "past the retained window it is removed");
    Ok(())
}

#[test]
fn kb_check_leaves_a_childs_own_tree_alone() -> TestResult {
    let w = ruled(RULE)?;
    let trees = w.kb.join(".git/writfold/trees");
    let kept = [
        "s1-1/.git",
        "s1-1/package.json",
        "s1-1/README.md",
        "s1/notes",
    ];
    for file in kept {
        put(&trees.join(file), "kept\n")?;
    }
    let real = i64::try_from(std::time::UNIX_EPOCH.elapsed()?.as_secs())?;
    for days in [0, 1, 15] {
        let said: Vec<String> = writfold_kb::check::census(&current(&w)?, real + days * 86_400)
            .into_iter()
            .filter_map(|p| p.outcome)
            .map(|(text, _)| text)
            .filter(|text| text.contains("tree state"))
            .collect();
        assert!(said.is_empty(), "{days}: {said:?}");
    }
    for file in kept {
        assert!(trees.join(file).is_file(), "{file} was removed");
    }
    Ok(())
}
