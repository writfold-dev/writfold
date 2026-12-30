//! A stop rule scoped by what the turn did (#754, #767): the harness's
//! stop site reads the same ledger and `admit` lines Core's guard site
//! writes, through the same kernel, so the same turn gives the same verdict
//! natively and under Claude Code's hooks.
use super::*;
use serde_json::json;

const SETTLE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"settle\"\nevent = \"stop\"\nkinds = [\"write\"]\nrequire = [\"run.current\"]\naction = \"block\"\nlimit = 2\n";

fn ruled(name: &str) -> TestResult<(writfold_runtime::testdir::Dir, PathBuf)> {
    let (dir, at) = kb(name)?;
    std::fs::write(at.join("notes.md"), "note\n")?;
    std::fs::write(at.join(".writfold/guards/settle.toml"), SETTLE)?;
    Ok((dir, at))
}

/// The file the turn touches: outside the fixture's `src/**` read rule so
/// first-look edit consults (#1584) test `settle` rather than `guidelines-first`.
fn file(edit: bool) -> &'static str {
    if edit { "notes.md" } else { "README.md" }
}

/// The main agent's stop under the native harness, after a turn that read
/// a file (`edit` false) or edited one (`edit` true).
fn native(at: &Path, edit: bool) -> TestResult<Decision> {
    let mut policy = CorePolicy::open(at, at, "s1", None)?;
    let (tool, kind) = match edit {
        true => ("edit", Kind::Write),
        false => ("read", Kind::Read),
    };
    let made = call(1, tool, kind, file(edit));
    assert_eq!(
        ask(&mut policy, Site::PreTool, &made).decision,
        Decision::Pass
    );
    returned(&mut policy, &made, Coverage::Whole);
    let stop = policy.consult(Asked {
        site: Site::Stop,
        agent: AgentId::MAIN,
        call: None,
        outcome: None,
        said: Some("Done."),
    });
    Ok(stop.decision.word())
}

/// The same turn under Claude Code's hooks.
fn hooked(at: &Path, edit: bool) -> Decision {
    let env = HookEnv {
        kb: Some(at.to_path_buf()),
        cwd: at.to_path_buf(),
        now: None,
        home: None,
    };
    let tool = if edit { "Edit" } else { "Read" };
    let event = |name: &str| {
        json!({"session_id": "s1", "cwd": at.display().to_string(), "hook_event_name": name,
            "tool_name": tool, "tool_use_id": "c1",
            "tool_input": {"file_path": at.join(file(edit)).display().to_string()}})
        .to_string()
    };
    writfold_kb::hook::run("pre-tool-use", &event("PreToolUse"), &env);
    writfold_kb::hook::run("post-tool-use", &event("PostToolUse"), &env);
    let stop = json!({"session_id": "s1", "cwd": at.display().to_string(),
        "stop_hook_active": false, "last_assistant_message": "done"});
    let out = writfold_kb::hook::run("stop", &stop.to_string(), &env);
    let value: Value = serde_json::from_str(&out.stdout).unwrap_or(Value::Null);
    match value["decision"] == "block" {
        true => Decision::Deny,
        false => Decision::Pass,
    }
}

#[test]
fn a_turn_with_no_call_ends_quietly_and_an_edit_turn_is_held() -> TestResult {
    let (_one, quiet) = ruled("scope-chat")?;
    let mut policy = CorePolicy::open(&quiet, &quiet, "s1", None)?;
    let stop = |p: &mut CorePolicy| {
        p.consult(Asked {
            site: Site::Stop,
            agent: AgentId::MAIN,
            call: None,
            outcome: None,
            said: Some("Done."),
        })
        .decision
    };
    assert_eq!(stop(&mut policy), Decision::Pass, "chat only");
    let (_two, edited) = ruled("scope-edit")?;
    assert_eq!(native(&edited, true)?, Decision::Deny, "an edit turn");
    Ok(())
}

#[test]
fn both_hosts_give_the_same_verdict_for_a_chat_turn_and_an_edit_turn() -> TestResult {
    for edit in [false, true] {
        let (_one, native_kb) = ruled(&format!("scope-both-native-{edit}"))?;
        let (_two, hook_kb) = ruled(&format!("scope-both-hook-{edit}"))?;
        let ours = native(&native_kb, edit)?;
        let theirs = hooked(&hook_kb, edit);
        assert_eq!(ours, theirs, "edit={edit}");
        let want = if edit { Decision::Deny } else { Decision::Pass };
        assert_eq!(ours, want, "edit={edit}");
    }
    Ok(())
}

#[test]
fn a_ledger_that_does_not_answer_keeps_the_rule_natively() -> TestResult {
    let (_dir, at) = ruled("scope-torn")?;
    let policy_ledger = at.join(".git/writfold/sessions/s1.jsonl");
    std::fs::create_dir_all(policy_ledger.parent().ok_or("parent")?)?;
    std::fs::write(&policy_ledger, "{\"schema\":")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let stop = policy.consult(Asked {
        site: Site::Stop,
        agent: AgentId::MAIN,
        call: None,
        outcome: None,
        said: Some("Done."),
    });
    assert_eq!(stop.decision, Decision::Deny);
    Ok(())
}

/// #916: what tells one obligation from another. A read brings nothing in;
/// another edit does.
#[test]
fn the_same_edit_owes_the_same_and_another_edit_owes_anew() -> TestResult {
    let (_dir, at) = ruled("scope-carried")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let mut made = 0;
    let mut after = |policy: &mut CorePolicy, edit: bool| -> TestResult<Verdict> {
        made += 1;
        let (tool, kind) = match edit {
            true => ("edit", Kind::Write),
            false => ("read", Kind::Read),
        };
        let one = call(made, tool, kind, file(edit));
        assert_eq!(ask(policy, Site::PreTool, &one).decision, Decision::Pass);
        returned(policy, &one, Coverage::Whole);
        Ok(policy.consult(Asked {
            site: Site::Stop,
            agent: AgentId::MAIN,
            call: None,
            outcome: None,
            said: Some("Done."),
        }))
    };
    let brought = |verdict: &Verdict| verdict.parts.as_ref().map(|parts| parts.brought.clone());
    let first = after(&mut policy, true)?;
    let parts = first.parts.as_ref().ok_or("no parts")?;
    assert_eq!(parts.rule.as_deref(), Some("settle"));
    assert_eq!(parts.file.as_deref(), Some(".writfold/guards/settle.toml"));
    assert!(matches!(parts.brought.as_slice(), [Some(_)]), "{parts:?}");
    let read = after(&mut policy, false)?;
    assert_eq!(brought(&read), brought(&first), "a read changes nothing");
    let again = after(&mut policy, true)?;
    assert_ne!(brought(&again), brought(&first), "an edit does");
    Ok(())
}
