//! `writfold kb guard selftest` (#717): each registered command is run as
//! written with a probe and must answer; a missing site, a command that
//! does not resolve, a rule the PreToolUse matcher does not show and a
//! required rule that did not load are findings; the probe writes
//! nothing; exit 0 when whole, 2 on any finding.
mod own_home;
use std::path::{Path, PathBuf};
use std::process::Output;

#[path = "scratch/mod.rs"]
mod scratch;
use scratch::Dir;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const WRITFOLD: &str = env!("CARGO_BIN_EXE_writfold");
const RULE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"forge\"\nevent = \"pre-tool-use\"\ntools = [\"mcp__forge__*\"]\nrequire = [\"run.current\"]\naction = \"deny\"\n";

fn git(dir: &Path, args: &[&str]) -> Result {
    let status = crate::own_home::command("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(args)
        .status()?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| "git failed".into())
}

/// A KB under Git with one rule, and a hooks file registering every site
/// as the plugin does (the matcher shows only Bash).
fn world(dir: &Dir, skip: Option<&str>) -> Result<(PathBuf, PathBuf)> {
    let kb = dir.join("kb");
    std::fs::create_dir_all(kb.join(".writfold/guards"))?;
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    std::fs::write(kb.join("inventory/assets/.keep"), "")?;
    std::fs::write(kb.join(".writfold/guards/forge.toml"), RULE)?;
    std::fs::write(kb.join("README.md"), "kb\n")?;
    git(&kb, &["init", "-q"])?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-qm", "kb"])?;
    let mut hooks = serde_json::Map::new();
    for (name, event) in [
        ("SessionStart", "session-start"),
        ("UserPromptSubmit", "user-prompt-submit"),
        ("PreCompact", "pre-compact"),
        ("PostCompact", "post-compact"),
        ("Stop", "stop"),
        ("PreToolUse", "pre-tool-use"),
        ("PostToolUse", "post-tool-use"),
        ("PostToolUseFailure", "post-tool-use-failure"),
        ("SubagentStart", "subagent-start"),
        ("SubagentStop", "subagent-stop"),
        ("SessionEnd", "session-end"),
        ("Interrupt", "interrupt"),
    ] {
        if skip == Some(name) {
            continue;
        }
        let command = format!("exec {WRITFOLD} kb hook {event}");
        let group = serde_json::json!({"matcher": "^(Bash)$", "hooks": [{"type": "command", "command": command, "timeout": 10}]});
        hooks.insert(name.into(), serde_json::json!([group]));
    }
    let file = dir.join("hooks.json");
    std::fs::write(&file, serde_json::json!({"hooks": hooks}).to_string())?;
    Ok((kb, file))
}

fn selftest(kb: &Path, hooks: &Path, extra: &[&str]) -> Result<Output> {
    Ok(crate::own_home::command(WRITFOLD)
        .args(["kb", "guard", "selftest", "--hooks"])
        .arg(hooks)
        .arg("--kb")
        .arg(kb)
        .arg("--cwd")
        .arg(kb)
        .args(extra)
        .env_remove("CLAUDE_PLUGIN_OPTION_POSTURE")
        .output()?)
}

fn text(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

#[test]
fn a_rule_the_matcher_does_not_show_is_a_finding_and_the_probe_writes_nothing() -> Result {
    let dir = Dir::new("selftest")?;
    let (kb, hooks) = world(&dir, None)?;
    let before = std::fs::read_dir(kb.join(".git"))?.count();
    let out = selftest(&kb, &hooks, &[])?;
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(said.contains("rule forge"), "{said}");
    assert!(said.contains("UNSEEN"), "{said}");
    assert!(
        said.contains("the PreToolUse matcher does not show mcp__forge__x"),
        "{said}"
    );
    assert!(
        said.contains("site pre-tool-use") && said.contains("rules=1 problems=0"),
        "{said}"
    );
    assert!(said.contains("next: "), "{said}");
    assert!(!kb.join(".git/writfold").exists(), "the probe wrote state");
    assert_eq!(std::fs::read_dir(kb.join(".git"))?.count(), before);
    Ok(())
}

#[test]
fn a_whole_registration_exits_0_and_a_missing_site_or_command_is_found() -> Result {
    let dir = Dir::new("selftest-whole")?;
    let (kb, hooks) = world(&dir, None)?;
    // Show the rule's tool to the matcher: whole.
    let widened = std::fs::read_to_string(&hooks)?.replace("^(Bash)$", "^(Bash|mcp__.*)$");
    std::fs::write(&hooks, widened)?;
    let out = selftest(&kb, &hooks, &[])?;
    let whole_text = text(&out);
    assert_eq!(out.status.code(), Some(0), "{whole_text}");
    assert!(
        whole_text.contains("driver hook-monitor")
            && whole_text.contains("decides reported events; tool IO is opaque to Core"),
        "{whole_text}"
    );
    let json = selftest(&kb, &hooks, &["--json"])?;
    let value: serde_json::Value = serde_json::from_slice(&json.stdout)?;
    assert_eq!(value["findings"], 0, "{value}");
    assert_eq!(value["driver"]["class"], "hook-monitor", "{value}");
    assert!(
        value["driver"]["summary"]
            .as_str()
            .is_some_and(|s| s.contains("decides reported events")),
        "{value}"
    );
    // A site not registered.
    let other = Dir::new("selftest-missing")?;
    let (kb2, hooks2) = world(&other, Some("Stop"))?;
    let out = selftest(&kb2, &hooks2, &[])?;
    assert_eq!(out.status.code(), Some(2));
    assert!(
        text(&out).contains("site stop") && text(&out).contains("MISSING"),
        "{}",
        text(&out)
    );
    // A command that does not resolve.
    let broken = std::fs::read_to_string(&hooks)?.replace(WRITFOLD, "/nonexistent/writfold");
    std::fs::write(&hooks, broken)?;
    let out = selftest(&kb, &hooks, &[])?;
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out).contains("FAILS"), "{}", text(&out));
    Ok(())
}

#[test]
fn a_required_rule_that_did_not_load_is_a_finding() -> Result {
    let dir = Dir::new("selftest-required")?;
    let (kb, hooks) = world(&dir, None)?;
    let widened = std::fs::read_to_string(&hooks)?.replace("^(Bash)$", "^(Bash|mcp__.*)$");
    std::fs::write(&hooks, widened)?;
    std::fs::write(
        kb.join(".writfold/guards.toml"),
        "schema = \"writfold-guard-site/1\"\nrequired = [\"publish-gates\"]\n",
    )?;
    let out = selftest(&kb, &hooks, &[])?;
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(
        said.contains("rule publish-gates") && said.contains("MISSING"),
        "{said}"
    );
    Ok(())
}

/// The failed-call site (#765): a registration file of a host version that
/// has no `PostToolUseFailure` is reported missing; registered, it answers.
#[test]
fn the_failed_call_registration_is_probed_and_reported_missing_when_absent() -> Result {
    let dir = Dir::new("selftest-failure")?;
    let (kb, hooks) = world(&dir, None)?;
    let widened = std::fs::read_to_string(&hooks)?.replace("^(Bash)$", "^(Bash|mcp__.*)$");
    std::fs::write(&hooks, widened)?;
    let out = selftest(&kb, &hooks, &[])?;
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(
        text(&out).contains("site post-tool-use-failure"),
        "{}",
        text(&out)
    );
    let other = Dir::new("selftest-failure-missing")?;
    let (kb2, hooks2) = world(&other, Some("PostToolUseFailure"))?;
    let out = selftest(&kb2, &hooks2, &[])?;
    assert_eq!(out.status.code(), Some(2));
    assert!(
        text(&out).contains("site post-tool-use-failure") && text(&out).contains("MISSING"),
        "{}",
        text(&out)
    );
    Ok(())
}
