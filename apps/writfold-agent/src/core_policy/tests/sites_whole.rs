//! The marks the harness's sites leave (#767, RFC 2026-12-19-sites-whole)
//! and the two-host rows that read them: `sites.whole` is met in a whole
//! session and refused with a hole, under both hosts alike; and a child's
//! write brings in the main agent's scoped stop rule under both hosts.
use super::*;
use serde_json::json;
use writfold_harness::tool::{Outcome, Receipt, Status};

const WHOLE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"whole\"\nevent = \"stop\"\nrequire = [\"sites.whole\"]\naction = \"block\"\nlimit = 2\n";
const SETTLE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"settle\"\nevent = \"stop\"\nkinds = [\"write\"]\nrequire = [\"run.current\"]\naction = \"block\"\nlimit = 2\n";

fn ruled(name: &str, rule: &str) -> TestResult<(writfold_runtime::testdir::Dir, PathBuf)> {
    let (dir, at) = kb(name)?;
    let id = rule.split('"').nth(3).ok_or("rule id")?;
    std::fs::write(at.join(format!(".writfold/guards/{id}.toml")), rule)?;
    Ok((dir, at))
}

fn outcome() -> Outcome {
    Outcome {
        pictures: Vec::new(),
        did: Vec::new(),
        status: Status::Ok,
        text: String::new(),
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Whole,
            lines: None,
        },
    }
}

/// One native call by `agent`: its pre site (unless `pre` is false), then
/// its post site.
fn native_call(policy: &mut CorePolicy, agent: u32, made: &Call, pre: bool) {
    let sites = if pre { vec![Site::PreTool] } else { vec![] };
    for site in sites.into_iter().chain([Site::PostTool]) {
        let done = outcome();
        policy.consult(Asked {
            site,
            agent: AgentId(agent),
            call: Some(made),
            outcome: (site == Site::PostTool).then_some(&done),
            said: None,
        });
    }
}

fn native_stop(policy: &mut CorePolicy, agent: u32) -> Decision {
    policy
        .consult(Asked {
            site: Site::Stop,
            agent: AgentId(agent),
            call: None,
            outcome: None,
            said: Some("Done."),
        })
        .decision
        .word()
}

fn ask_start(policy: &mut CorePolicy) {
    policy.consult(Asked {
        site: Site::SessionStart,
        agent: AgentId::MAIN,
        call: None,
        outcome: None,
        said: None,
    });
}

fn env(at: &Path) -> HookEnv {
    HookEnv {
        kb: Some(at.to_path_buf()),
        cwd: at.to_path_buf(),
        now: None,
        home: None,
    }
}

/// Claude Code's hooks for one call (by a child when `child`); `pre` false
/// leaves the call's pre-tool hook out.
fn hooked_call(at: &Path, child: bool, tool: &str, file: &str, pre: bool) {
    let mut event = json!({"session_id": "s1", "cwd": at.display().to_string(),
        "tool_name": tool, "tool_use_id": "c1",
        "tool_input": {"file_path": at.join(file).display().to_string()}});
    if child {
        event["agent_id"] = "agent-1".into();
        event["agent_type"] = "worker".into();
    }
    if pre {
        event["hook_event_name"] = "PreToolUse".into();
        writfold_kb::hook::run("pre-tool-use", &event.to_string(), &env(at));
    }
    event["hook_event_name"] = "PostToolUse".into();
    writfold_kb::hook::run("post-tool-use", &event.to_string(), &env(at));
}

fn hooked_start(at: &Path) {
    let start = json!({"session_id": "s1", "cwd": at.display().to_string(),
        "hook_event_name": "SessionStart", "source": "startup"});
    writfold_kb::hook::run("session-start", &start.to_string(), &env(at));
}

fn hooked_stop(at: &Path) -> Decision {
    let stop = json!({"session_id": "s1", "cwd": at.display().to_string(),
        "stop_hook_active": false, "last_assistant_message": "done"});
    let out = writfold_kb::hook::run("stop", &stop.to_string(), &env(at));
    let value: Value = serde_json::from_str(&out.stdout).unwrap_or(Value::Null);
    match value["decision"] == "block" {
        true => Decision::Deny,
        false => Decision::Pass,
    }
}

fn marks(at: &Path) -> String {
    std::fs::read_to_string(at.join(".git/writfold/seen/s1.seen")).unwrap_or_default()
}

/// A session that started, made one call and stops, with the call's pre
/// site left out when `hole`.
fn whole_native(at: &Path, hole: bool) -> TestResult<(Decision, String)> {
    let mut policy = CorePolicy::open(at, at, "s1", None)?;
    ask_start(&mut policy);
    let made = call(1, "read", Kind::Read, "README.md");
    native_call(&mut policy, 0, &made, !hole);
    let verdict = native_stop(&mut policy, 0);
    Ok((verdict, marks(at)))
}

#[test]
fn sites_whole_is_met_in_a_whole_session_and_refused_with_a_hole_under_both_hosts() -> TestResult {
    for hole in [false, true] {
        let (_one, native_kb) = ruled(&format!("whole-native-{hole}"), WHOLE)?;
        let (_two, hook_kb) = ruled(&format!("whole-hook-{hole}"), WHOLE)?;
        let (ours, left) = whole_native(&native_kb, hole)?;
        hooked_start(&hook_kb);
        hooked_call(&hook_kb, false, "Read", "README.md", !hole);
        let theirs = hooked_stop(&hook_kb);
        let want = if hole { Decision::Deny } else { Decision::Pass };
        assert_eq!(ours, want, "hole={hole}\n{left}");
        assert_eq!(theirs, want, "hole={hole}\n{}", marks(&hook_kb));
        assert!(left.contains("site session-start"), "{left}");
        assert!(left.contains("post read"), "{left}");
        assert_eq!(left.contains("pre read pass"), !hole, "{left}");
    }
    Ok(())
}

/// The main agent's stop after a child's call (a write when `write`).
fn child_native(at: &Path, write: bool) -> TestResult<Decision> {
    let mut policy = CorePolicy::open(at, at, "s1", None)?;
    ask_start(&mut policy);
    policy.started(AgentId(1), "worker");
    let (tool, kind, file) = match write {
        true => ("edit", Kind::Write, "src/a.rs"),
        false => ("read", Kind::Read, "README.md"),
    };
    let made = call(1, tool, kind, file);
    native_call(&mut policy, 1, &made, true);
    assert_eq!(native_stop(&mut policy, 1), Decision::Pass, "the child");
    Ok(native_stop(&mut policy, 0))
}

#[test]
fn a_childs_write_brings_in_the_main_agents_rule_under_both_hosts() -> TestResult {
    for write in [false, true] {
        let (_one, native_kb) = ruled(&format!("child-write-native-{write}"), SETTLE)?;
        let (_two, hook_kb) = ruled(&format!("child-write-hook-{write}"), SETTLE)?;
        let ours = child_native(&native_kb, write)?;
        let (tool, file) = if write {
            ("Edit", "src/a.rs")
        } else {
            ("Read", "README.md")
        };
        hooked_start(&hook_kb);
        hooked_call(&hook_kb, true, tool, file, true);
        let theirs = hooked_stop(&hook_kb);
        let want = if write {
            Decision::Deny
        } else {
            Decision::Pass
        };
        assert_eq!(ours, want, "write={write}");
        assert_eq!(theirs, want, "write={write}");
    }
    Ok(())
}

#[test]
fn a_childs_stop_leaves_the_start_mark_it_implies() -> TestResult {
    let (_dir, at) = ruled("child-marks", WHOLE)?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    ask_start(&mut policy);
    policy.started(AgentId(1), "worker");
    assert_eq!(native_stop(&mut policy, 1), Decision::Pass);
    let left = marks(&at);
    assert!(left.contains("site subagent-start"), "{left}");
    assert!(left.contains("site subagent-stop"), "{left}");
    assert_eq!(native_stop(&mut policy, 0), Decision::Pass, "{left}");
    Ok(())
}
