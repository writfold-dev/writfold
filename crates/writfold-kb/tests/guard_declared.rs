//! `repos = ["@declared"]` (#248): a rule takes a repository only when
//! some remote of it is at a declared URL (`.writfold/repos/`). Membership
//! is `account::search` over the clone's remotes, so a clone whose remotes
//! cannot be read keeps the rule (`doubt_keeps_rule`); a gist, a fork at
//! another URL and a clone with no remote are not taken.
mod support;

use serde_json::{Value, json};
use std::path::Path;
use support::{NOW, TestResult, World, git, ready};
use writfold_kb::hook::{HookEnv, run};

const RULE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"push\"\nevent = \"pre-tool-use\"\ncommands = [\"git push\"]\nrepos = [\"@declared\"]\nrequire = [\"never\"]\naction = \"deny\"\n";
const URL: &str = "https://example.org/org/service.git";

fn put(path: &Path, text: &str) -> TestResult {
    std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
    std::fs::write(path, text)?;
    Ok(())
}

fn decision(w: &World) -> String {
    let e = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": "PreToolUse", "tool_name": "Bash",
        "tool_input": {"command": "git push"}});
    let env = HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    };
    let out = run("pre-tool-use", &e.to_string(), &env);
    let v: Value = serde_json::from_str(&out.stdout).unwrap_or(Value::Null);
    v["hookSpecificOutput"]["permissionDecision"]
        .as_str()
        .unwrap_or("pass")
        .to_owned()
}

#[test]
fn only_a_clone_at_a_declared_url_is_taken() -> TestResult {
    let w = ready()?;
    put(&w.kb.join(".writfold/guards/push.toml"), RULE)?;
    put(
        &w.kb.join(".writfold/repos/service.toml"),
        &format!("schema = \"writfold-repo/1\"\nname = \"org/service\"\nurl = \"{URL}\"\n"),
    )?;
    assert_eq!(
        decision(&w),
        "pass",
        "a clone with no remote is not declared"
    );
    git(
        &w.code,
        &[
            "remote",
            "add",
            "origin",
            "https://gist.example.org/abc.git",
        ],
    )?;
    assert_eq!(decision(&w), "pass", "a gist is not declared");
    git(&w.code, &["remote", "set-url", "origin", URL])?;
    assert_eq!(decision(&w), "deny", "the declared clone is taken");
    // Remotes that cannot be read are a doubt, which keeps the rule.
    use std::os::unix::fs::PermissionsExt;
    let config = w.code.join(".git/config");
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o000))?;
    let doubt = decision(&w);
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o644))?;
    assert_eq!(doubt, "deny", "cannot tell is not \"not declared\"");
    Ok(())
}

#[test]
fn a_name_may_not_start_with_at() -> TestResult {
    let w = ready()?;
    put(
        &w.kb.join(".writfold/guards/push.toml"),
        &RULE.replace("@declared", "@other"),
    )?;
    let mut request = w.request(writfold_kb::Verb::Lint {
        paths: Vec::new(),
        repo: None,
        records: false,
        deny_warnings: false,
        rename: None,
    });
    request.json = true;
    let output = writfold_kb::run(&request)?;
    assert!(
        output.text.contains("a name may not start with @"),
        "{}",
        output.text
    );
    Ok(())
}
