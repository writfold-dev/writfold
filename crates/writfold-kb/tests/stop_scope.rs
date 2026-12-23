//! A stop rule scoped by what the turn did (#754, RFC
//! 2026-12-19-stop-scope): a rule with scope keys is judged at a stop only
//! when the stopping actor, or an actor it started, made a call its keys
//! take, read from the ledger written at the call; a doubt keeps the rule.
mod support;

use serde_json::{Value, json};
use support::{NOW, TestResult, World, world};
use writfold_kb::hook::{HookEnv, run};

const RULE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"settle\"\nevent = \"stop\"\nkinds = [\"write\"]\nrequire = [\"run.current\"]\n";
const OTHER: &str = "schema = \"writfold-guard-rule/1\"\nid = \"other\"\nevent = \"stop\"\nagents = [\"*\"]\nrequire = [\"saw:shell:true\"]\naction = \"block\"\nlimit = 3\n";

fn ruled(rules: &[(&str, &str)]) -> TestResult<World> {
    let w = world(&[])?;
    for (id, text) in rules {
        let path = w.kb.join(format!(".writfold/guards/{id}.toml"));
        std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
        std::fs::write(path, text)?;
    }
    Ok(w)
}

fn block(rule: &str) -> String {
    format!("{rule}action = \"block\"\nlimit = 2\n")
}

fn env(w: &World) -> HookEnv {
    HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    }
}

fn fire(w: &World, event: &str, extra: Value) -> Value {
    let mut e = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "last_assistant_message": "done"});
    for (k, v) in extra.as_object().into_iter().flatten() {
        e[k] = v.clone();
    }
    let out = run(event, &e.to_string(), &env(w));
    serde_json::from_str(&out.stdout).unwrap_or(Value::Null)
}

fn call(w: &World, name: &str, tool: &str, id: &str, extra: Value) -> Value {
    let input = match tool {
        "Edit" => json!({"file_path": w.code.join("src/lib.rs").display().to_string()}),
        "Read" => json!({"file_path": w.code.join("README.md").display().to_string()}),
        _ => json!({"command": "git log"}),
    };
    let mut e = json!({"tool_name": tool, "tool_input": input, "tool_use_id": id,
        "hook_event_name": name});
    for (k, v) in extra.as_object().into_iter().flatten() {
        e[k] = v.clone();
    }
    let event = if name == "PreToolUse" {
        "pre-tool-use"
    } else {
        "post-tool-use"
    };
    fire(w, event, e)
}

fn pre_post(w: &World, tool: &str, id: &str, extra: Value) {
    call(w, "PreToolUse", tool, id, extra.clone());
    call(w, "PostToolUse", tool, id, extra);
}

fn ledger(w: &World) -> String {
    std::fs::read_to_string(w.kb.join(".git/writfold/sessions/s1.jsonl")).unwrap_or_default()
}

#[test]
fn a_chat_only_session_is_not_blocked_and_an_edit_session_is() -> TestResult {
    let w = ruled(&[("settle", &block(RULE))])?;
    let quiet = fire(&w, "stop", json!({"stop_hook_active": false}));
    assert!(quiet["decision"].is_null(), "no call: {quiet}");
    let w = ruled(&[("settle", &block(RULE))])?;
    pre_post(&w, "Read", "t1", json!({}));
    pre_post(&w, "Bash", "t2", json!({}));
    let read = fire(&w, "stop", json!({"stop_hook_active": false}));
    assert!(read["decision"].is_null(), "reads and a shell call: {read}");
    pre_post(&w, "Edit", "t3", json!({}));
    let edit = fire(&w, "stop", json!({"stop_hook_active": false}));
    assert_eq!(edit["decision"], "block", "{edit}");
    let reason = edit["reason"].as_str().ok_or("no reason")?;
    assert!(reason.contains("brought in by: write (Edit)"), "{reason}");
    Ok(())
}

#[test]
fn a_call_let_through_with_no_post_event_brings_the_rule_in() -> TestResult {
    let w = ruled(&[("settle", &block(RULE))])?;
    call(&w, "PreToolUse", "Edit", "t1", json!({}));
    let out = fire(&w, "stop", json!({"stop_hook_active": false}));
    assert_eq!(out["decision"], "block", "{out}");
    Ok(())
}

#[test]
fn a_torn_ledger_and_marks_with_no_lines_keep_the_rule() -> TestResult {
    let w = ruled(&[("settle", &block(RULE))])?;
    pre_post(&w, "Read", "t1", json!({}));
    let path = w.kb.join(".git/writfold/sessions/s1.jsonl");
    let mut text = std::fs::read_to_string(&path)?;
    text.push_str("{\"schema\":");
    std::fs::write(&path, text)?;
    let torn = fire(&w, "stop", json!({"stop_hook_active": false}));
    assert_eq!(torn["decision"], "block", "{torn}");
    let w = ruled(&[("settle", &block(RULE))])?;
    pre_post(&w, "Read", "t1", json!({}));
    std::fs::remove_file(w.kb.join(".git/writfold/sessions/s1.jsonl"))?;
    let marks = fire(&w, "stop", json!({"stop_hook_active": false}));
    assert_eq!(marks["decision"], "block", "{marks}");
    Ok(())
}

#[test]
fn a_childs_edit_brings_in_the_main_agents_rule_and_its_own_and_not_a_siblings() -> TestResult {
    let own = format!(
        "{}agents = [\"worker\"]\n",
        block(RULE).replace("id = \"settle\"", "id = \"own\"")
    );
    let w = ruled(&[("settle", &block(RULE)), ("own", &own)])?;
    let child = json!({"agent_id": "a1", "agent_type": "worker"});
    pre_post(&w, "Edit", "t1", child.clone());
    let main = fire(&w, "stop", json!({"stop_hook_active": false}));
    assert_eq!(main["decision"], "block", "main agent: {main}");
    let mine = fire(
        &w,
        "subagent-stop",
        json!({"agent_id": "a1", "agent_type": "worker"}),
    );
    assert_eq!(mine["decision"], "block", "the child's own: {mine}");
    let sibling = fire(
        &w,
        "subagent-stop",
        json!({"agent_id": "b2", "agent_type": "worker"}),
    );
    assert!(sibling["decision"].is_null(), "a sibling's rule: {sibling}");
    Ok(())
}

#[test]
fn a_rule_left_out_spends_nothing_of_another_rules_limit() -> TestResult {
    let w = ruled(&[("settle", &block(RULE)), ("other", OTHER)])?;
    let first = fire(&w, "stop", json!({"stop_hook_active": false}));
    assert_eq!(first["decision"], "block", "{first}");
    let reason = first["reason"].as_str().ok_or("reason")?;
    assert!(
        reason.contains("other") && !reason.contains("settle"),
        "{reason}"
    );
    assert!(ledger(&w).is_empty());
    Ok(())
}

fn shell_call(w: &World, id: &str, command: &str, name: &str) -> Value {
    let e = json!({"tool_name": "Bash", "tool_input": {"command": command}, "tool_use_id": id,
        "hook_event_name": name});
    fire(
        w,
        if name == "PreToolUse" {
            "pre-tool-use"
        } else {
            "post-tool-use"
        },
        e,
    )
}

#[test]
fn a_file_a_shell_call_wrote_counts_and_one_it_did_not_write_does_not() -> TestResult {
    let w = ruled(&[("settle", &block(RULE))])?;
    shell_call(&w, "t1", "git log", "PreToolUse");
    shell_call(&w, "t1", "git log", "PostToolUse");
    let quiet = fire(&w, "stop", json!({"stop_hook_active": false}));
    assert!(
        quiet["decision"].is_null(),
        "a shell call that wrote nothing: {quiet}"
    );
    let command = "echo x > notes.txt";
    shell_call(&w, "t2", command, "PreToolUse");
    std::fs::write(w.code.join("notes.txt"), "x")?;
    shell_call(&w, "t2", command, "PostToolUse");
    let wrote = fire(&w, "stop", json!({"stop_hook_active": false}));
    assert_eq!(wrote["decision"], "block", "{wrote}");
    Ok(())
}

#[test]
fn a_shell_call_with_no_post_event_keeps_a_write_rule_on_a_doubt() -> TestResult {
    let w = ruled(&[("settle", &block(RULE))])?;
    shell_call(&w, "t1", "echo x > a.txt", "PreToolUse");
    let kept = fire(&w, "stop", json!({"stop_hook_active": false}));
    assert_eq!(kept["decision"], "block", "{kept}");
    let reason = kept["reason"].as_str().ok_or("reason")?;
    assert!(reason.contains("kept on a doubt"), "{reason}");
    Ok(())
}

fn fault(extra: &str) -> String {
    let text = format!(
        "schema = \"writfold-guard-rule/1\"\nid = \"r\"\nevent = \"stop\"\nrequire = [\"run.current\"]\n{extra}"
    );
    match writfold_kb::guard::rules::parse(&text, "r", "r.toml") {
        Ok(_) => String::new(),
        Err(report) => report
            .diagnostics
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
            .join("; "),
    }
}

#[test]
fn the_scope_keys_are_checked_on_a_stop_rule() {
    assert_eq!(
        fault("kinds = [\"write\"]\npaths = [\"src/**\"]\nrepos = [\"*\", \"!notes\"]\n"),
        ""
    );
    assert_eq!(
        fault("commands = [\"git push\"]\ncommand_has = [\"--force\"]\n"),
        ""
    );
    assert!(fault("paths = [\"src/**\"]\n").contains("paths"));
    assert!(fault("command_has = [\"--force\"]\n").contains("command_has"));
    assert!(fault("kinds = [\"shell\"]\ncommands = [\"git push\"]\n").contains("both set"));
    assert!(fault("kinds = [\"wirte\"]\n").contains("unknown kind"));
}

fn status_row(w: &World, id: &str) -> TestResult<Value> {
    let mut request = w.request(writfold_kb::Verb::Guard(
        writfold_kb::guard::GuardVerb::Status,
    ));
    request.cwd = w.code.clone();
    request.now = Some(NOW + 3600);
    request.json = true;
    request.kb = Some(w.kb.clone());
    let out = writfold_kb::run(&request)?;
    let v: Value = serde_json::from_str(&out.text)?;
    v["rows"]
        .as_array()
        .ok_or("rows")?
        .iter()
        .find(|r| r["id"] == id)
        .cloned()
        .ok_or_else(|| "no row".into())
}

#[test]
fn status_and_log_say_when_a_rule_is_left_out_and_when_it_is_brought_in() -> TestResult {
    let w = ruled(&[("settle", &block(RULE))])?;
    pre_post(&w, "Read", "t1", json!({}));
    fire(&w, "stop", json!({"stop_hook_active": false}));
    let text = serde_json::to_string(&status_row(&w, "settle")?)?;
    assert!(
        text.contains("not-in-scope") || text.contains("scope"),
        "{text}"
    );
    let log = std::fs::read_to_string(w.kb.join(".git/writfold/guard-log.jsonl"))?;
    assert!(log.contains("\"kind\":\"not-in-scope\""), "{log}");
    Ok(())
}

#[test]
fn guard_check_with_a_session_writes_the_admit_line_stop_reads() -> TestResult {
    let w = ruled(&[("settle", &block(RULE))])?;
    let env = env(&w);
    let args = writfold_kb::guard::check::Args {
        kind: Some("file.write".into()),
        path: Some("src/lib.rs".into()),
        session: Some("s1".into()),
        cwd: Some(w.code.display().to_string()),
        ..Default::default()
    };
    let out = writfold_kb::guard::check::run(&args, &env);
    assert_eq!(out.exit, 0, "{}", out.stderr);
    assert!(ledger(&w).contains("\"event\":\"admit\""), "{}", ledger(&w));
    let stop = writfold_kb::guard::check::run(
        &writfold_kb::guard::check::Args {
            stop: true,
            session: Some("s1".into()),
            cwd: Some(w.code.display().to_string()),
            ..Default::default()
        },
        &env,
    );
    assert_eq!(stop.exit, 3, "{}", stop.stdout);
    Ok(())
}

#[test]
fn a_flow_stop_row_takes_the_scope_keys_and_flow_show_says_so() -> TestResult {
    let w = world(&[])?;
    let flow = "schema = \"writfold-flow/1\"\nid = \"change\"\n\n[[stop]]\nid = \"settle\"\nkinds = [\"write\"]\npaths = [\"src/**\"]\nrequire = [\"run.current\"]\nlimit = 2\n";
    let path = w.kb.join(".writfold/flows/change.toml");
    std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
    std::fs::write(path, flow)?;
    let quiet = fire(&w, "stop", json!({"stop_hook_active": false}));
    assert!(quiet["decision"].is_null(), "{quiet}");
    pre_post(&w, "Edit", "t1", json!({}));
    let blocked = fire(&w, "stop", json!({"stop_hook_active": false}));
    assert_eq!(blocked["decision"], "block", "{blocked}");
    let ws = writfold_kb::workspace::discover(Some(&w.kb), &w.code)?;
    let shown = writfold_kb::guard::flow_text::show(&ws, &w.code, None);
    assert!(
        shown.contains("at the end of a turn that wrote to src/**: a current run"),
        "{shown}"
    );
    Ok(())
}

#[test]
fn an_edit_in_an_excluded_repository_does_not_bring_the_rule_in() -> TestResult {
    let rule = RULE.replace("kinds", "repos = [\"*\", \"!demo-service\"]\nkinds");
    let w = ruled(&[("settle", &block(&rule))])?;
    pre_post(&w, "Edit", "t1", json!({}));
    let out = fire(&w, "stop", json!({"stop_hook_active": false}));
    assert!(out["decision"].is_null(), "{out}");
    Ok(())
}

/// What the last turn ended owing blocks no more in the next one (#932): it
/// is told once, as context, until something brings the rule in again.
#[test]
fn an_obligation_carried_from_the_last_turn_does_not_block_again() -> TestResult {
    let limit_one = format!("{RULE}action = \"block\"\n");
    let w = ruled(&[("settle", &limit_one)])?;
    let stop = |active: bool| fire(&w, "stop", json!({"stop_hook_active": active}));
    let words = |out: &Value| out["hookSpecificOutput"]["additionalContext"].clone();
    pre_post(&w, "Edit", "t1", json!({}));
    assert_eq!(stop(false)["decision"], "block");
    let spent = stop(true);
    assert!(
        spent["decision"].is_null() && words(&spent).is_null(),
        "{spent}"
    );
    // The next turn does nothing that brings the rule in.
    let next = stop(false);
    assert!(next["decision"].is_null(), "{next}");
    let told = words(&next);
    let told = told.as_str().ok_or("the model is told")?;
    assert!(
        told.starts_with("still owed from an earlier turn: ") && told.contains("settle"),
        "{told}"
    );
    let after = stop(false);
    assert!(
        after["decision"].is_null() && words(&after).is_null(),
        "told once: {after}"
    );
    // Another call brings it in: what is owed is no longer only the old.
    pre_post(&w, "Edit", "t2", json!({}));
    assert_eq!(stop(false)["decision"], "block");
    Ok(())
}

/// A rule without scope keys cannot tell one obligation from another, so it
/// is never carried; a child's carried obligation is its own.
#[test]
fn carrying_needs_to_know_the_obligation_and_is_per_actor() -> TestResult {
    let unscoped = "schema = \"writfold-guard-rule/1\"\nid = \"settle\"\nevent = \"stop\"\nrequire = [\"run.current\"]\naction = \"block\"\n";
    let w = ruled(&[("settle", unscoped)])?;
    let stop = |active: bool| fire(&w, "stop", json!({"stop_hook_active": active}));
    assert_eq!(stop(false)["decision"], "block");
    assert!(stop(true)["decision"].is_null());
    assert_eq!(stop(false)["decision"], "block", "a new turn, as before");

    let both = format!("{RULE}action = \"block\"\nagents = [\"*\"]\n");
    let w = ruled(&[("settle", &both)])?;
    let child = json!({"agent_id": "c1", "agent_type": "worker"});
    let stop = |extra: &Value, active: bool| {
        let mut event = extra.clone();
        event["stop_hook_active"] = json!(active);
        fire(&w, "subagent-stop", event)
    };
    pre_post(&w, "Edit", "t1", child.clone());
    assert_eq!(stop(&child, false)["decision"], "block");
    assert!(stop(&child, true)["decision"].is_null());
    let again = stop(&child, false);
    assert!(again["decision"].is_null(), "{again}");
    assert_eq!(
        again["hookSpecificOutput"]["hookEventName"], "SubagentStop",
        "{again}"
    );
    // The main agent was never given its chance.
    let main = fire(&w, "stop", json!({"stop_hook_active": false}));
    assert_eq!(main["decision"], "block", "{main}");
    Ok(())
}
