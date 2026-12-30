//! The guard site's posture (#184): without `.writfold/guards.toml` or
//! `--posture` nothing changes; under `ask` or `deny` each undecided cause
//! gets that decision with a reason naming it; a judged decision is the
//! same under every posture; the effective posture is the stricter of the
//! file's and the registration's.
mod support;

use serde_json::{Value, json};
use std::path::Path;
use support::{NOW, TestResult, World, world};
use writfold_kb::guard::check::{Args, Posture, run as check};
use writfold_kb::hook::{HookEnv, HookOutput, run, run_with};

const COMMIT: &str = "schema = \"writfold-guard-rule/1\"\nid = \"commit\"\nevent = \"pre-tool-use\"\ncommands = [\"git commit\"]\nrequire = [\"run.current\"]\naction = \"deny\"\n";
const BROKEN: &str = "schema = \"writfold-guard-rule/1\"\nid = \"broken\"\nevent = \"pre-tool-use\"\ncommands = [\"git push\"]\nrequire = [\"gates.mett\"]\naction = \"deny\"\n";
const SITE: &str = "schema = \"writfold-guard-site/1\"\n";

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

fn env_at(w: &World, kb: &Path) -> HookEnv {
    HookEnv {
        home: None,
        kb: Some(kb.to_path_buf()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    }
}

fn event(w: &World, command: &str) -> String {
    json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": "PreToolUse", "tool_name": "Bash",
        "tool_input": {"command": command}})
    .to_string()
}

fn hook(w: &World, input: &str, posture: Posture) -> HookOutput {
    run_with("pre-tool-use", input, &env_at(w, &w.kb), posture)
}

/// The decision (`allow` when silent) and the reason.
fn decided(out: &HookOutput) -> TestResult<(String, String)> {
    if out.stdout.is_empty() {
        return Ok(("allow".into(), String::new()));
    }
    let value: Value = serde_json::from_str(&out.stdout)?;
    let specific = &value["hookSpecificOutput"];
    let decision = specific["permissionDecision"].as_str().ok_or("decision")?;
    let reason = specific["permissionDecisionReason"]
        .as_str()
        .ok_or("reason")?;
    Ok((decision.into(), reason.into()))
}

fn word(p: Posture) -> &'static str {
    match p {
        Posture::Open => "allow",
        Posture::Ask => "ask",
        Posture::Deny => "deny",
    }
}

/// Under each posture, `input` gets the posture's word and a reason
/// naming `cause`; under `open` it passes as before.
fn undecided_by(w: &World, input: &str, cause: &str) -> TestResult {
    let open = hook(w, input, Posture::Open);
    assert_eq!(decided(&open)?.0, "allow", "{open:?}");
    assert_eq!(open, run("pre-tool-use", input, &env_at(w, &w.kb)));
    for posture in [Posture::Ask, Posture::Deny] {
        let (decision, reason) = decided(&hook(w, input, posture))?;
        assert_eq!(decision, word(posture), "{cause}: {reason}");
        assert!(
            reason.contains(cause) && reason.contains(&format!("posture {}", posture.name())),
            "{cause}: {reason}"
        );
        assert!(reason.contains("posture = \"open\""), "{reason}");
    }
    Ok(())
}

#[test]
fn an_unparsable_rule_is_undecided_under_a_closed_posture() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/guards/broken.toml"), BROKEN)?;
    undecided_by(&w, &event(&w, "git status"), "broken.toml")
}

#[test]
fn an_unparsable_site_file_is_undecided_under_the_registration() -> TestResult {
    let w = world(&[])?;
    put(
        &w.kb.join(".writfold/guards.toml"),
        "schema = \"writfold-guard-site/1\"\nposture = \"shut\"\n",
    )?;
    undecided_by(&w, &event(&w, "git status"), "unknown posture")
}

#[test]
fn a_required_rule_that_did_not_load_is_undecided() -> TestResult {
    let w = world(&[])?;
    put(
        &w.kb.join(".writfold/guards.toml"),
        &format!("{SITE}required = [\"commit\"]\n"),
    )?;
    undecided_by(
        &w,
        &event(&w, "git status"),
        "required rule commit did not load",
    )?;
    put(&w.kb.join(".writfold/guards/commit.toml"), COMMIT)?;
    assert_eq!(
        decided(&hook(&w, &event(&w, "git status"), Posture::Deny))?.0,
        "allow"
    );
    Ok(())
}

#[test]
fn no_kb_and_input_that_is_not_an_event_are_undecided() -> TestResult {
    let w = world(&[])?;
    undecided_by(&w, "not json", "stdin is not a JSON object")?;
    let gone = w.base.join("no-such-kb");
    for posture in [Posture::Ask, Posture::Deny] {
        let out = run_with(
            "pre-tool-use",
            &event(&w, "ls"),
            &env_at(&w, &gone),
            posture,
        );
        assert_eq!(decided(&out)?.0, word(posture), "{out:?}");
    }
    let open = run_with(
        "pre-tool-use",
        &event(&w, "ls"),
        &env_at(&w, &gone),
        Posture::Open,
    );
    assert!(open.stdout.is_empty(), "{open:?}");
    Ok(())
}

#[test]
fn a_judged_decision_is_the_same_under_every_posture() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/guards/commit.toml"), COMMIT)?;
    for command in ["git commit -m x", "git status"] {
        let open = hook(&w, &event(&w, command), Posture::Open);
        for posture in [Posture::Ask, Posture::Deny] {
            assert_eq!(hook(&w, &event(&w, command), posture), open, "{command}");
        }
    }
    Ok(())
}

#[test]
fn the_effective_posture_is_the_stricter_of_file_and_registration() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/guards/broken.toml"), BROKEN)?;
    put(
        &w.kb.join(".writfold/guards.toml"),
        &format!("{SITE}posture = \"ask\"\n"),
    )?;
    let input = event(&w, "git status");
    assert_eq!(decided(&hook(&w, &input, Posture::Open))?.0, "ask");
    assert_eq!(decided(&hook(&w, &input, Posture::Deny))?.0, "deny");
    let args = Args {
        kind: Some("shell".into()),
        command: Some("git status".into()),
        ..Args::default()
    };
    let out = check(&args, &env_at(&w, &w.kb));
    assert_eq!(out.exit, 2, "{}", out.stdout);
    assert!(
        out.stdout.contains("basis=undecided posture=ask"),
        "{}",
        out.stdout
    );
    let bare = Args {
        kind: Some("shell".into()),
        posture: Some("deny".into()),
        ..Args::default()
    };
    assert_eq!(
        check(&bare, &env_at(&w, &w.kb)).exit,
        3,
        "a usage error under deny"
    );
    Ok(())
}

#[test]
fn lint_names_a_missing_required_rule_and_warns_on_an_audit_one() -> TestResult {
    let w = world(&[])?;
    let audit = COMMIT.replace(
        "action = \"deny\"\n",
        "action = \"deny\"\nmode = \"audit\"\naudit_until = \"2099-12-31\"\n",
    );
    put(&w.kb.join(".writfold/guards/commit.toml"), &audit)?;
    put(
        &w.kb.join(".writfold/guards.toml"),
        &format!("{SITE}posture = \"deny\"\nrequired = [\"commit\", \"push\"]\n"),
    )?;
    let mut request = w.request(writfold_kb::Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: false,
        rename: None,
    });
    request.json = true;
    let (text, exit) = w.run(&request)?;
    assert_ne!(exit, 0, "{text}");
    let body: Value = serde_json::from_str(&text)?;
    let found = body["diagnostics"].as_array().ok_or("diagnostics")?;
    let code = |c: &str| {
        found
            .iter()
            .find(|d| d["code"] == c && d["file"] == ".writfold/guards.toml")
    };
    let missing = code("ref.undefined").ok_or("ref.undefined")?;
    assert!(
        missing["message"].as_str().unwrap_or("").contains("push"),
        "{text}"
    );
    let audit = code("policy.required-audit").ok_or("policy.required-audit")?;
    assert_eq!(audit["severity"], "warning", "{text}");
    Ok(())
}

#[test]
fn kb_policy_lists_the_site_file_and_counts_it_in_the_identity() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/guards/commit.toml"), COMMIT)?;
    let identity = |w: &World| -> TestResult<(String, String)> {
        let (text, _) =
            w.run(&w.request(writfold_kb::Verb::Policy(writfold_kb::PolicyVerb::Show)))?;
        let id = text
            .split_whitespace()
            .find_map(|word| word.strip_prefix("identity="))
            .ok_or_else(|| format!("no identity: {text}"))?
            .to_owned();
        Ok((id, text))
    };
    let (before, text) = identity(&w)?;
    assert!(!text.contains("guard-site"), "{text}");
    put(
        &w.kb.join(".writfold/guards.toml"),
        &format!("{SITE}posture = \"deny\"\nrequired = [\"commit\"]\n"),
    )?;
    let (after, text) = identity(&w)?;
    assert_ne!(before, after);
    assert!(text.contains("posture=deny required=commit"), "{text}");
    Ok(())
}

/// #715: a member nobody read, where some rule names commands, is
/// undecided under a closed posture and named; under `open` nothing
/// changes; a rule's own refusal is kept whatever was left; and with no
/// rule that names commands nothing is left undecided.
#[test]
fn a_member_nobody_read_is_undecided_where_rules_name_commands() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/guards/commit.toml"), COMMIT)?;
    let line = event(&w, "bash -c \"$CMD\"");
    let open = hook(&w, &line, Posture::Open);
    assert_eq!(decided(&open)?.0, "allow", "{open:?}");
    for posture in [Posture::Ask, Posture::Deny] {
        let (decision, reason) = decided(&hook(&w, &line, posture))?;
        assert_eq!(decision, word(posture), "{reason}");
        assert!(
            reason.contains(
                "not decided: bash -c $CMD runs its arguments, and rules here name commands"
            ),
            "{reason}"
        );
        assert!(
            reason.contains("next: write the command out, or ask the operator"),
            "{reason}"
        );
    }
    // Read through, nothing is left: the call is judged as written.
    let read = event(&w, "bash -c 'git status'");
    assert_eq!(decided(&hook(&w, &read, Posture::Deny))?.0, "allow");
    // A refusal is kept whatever else was left.
    let refused = event(&w, "bash -c \"$CMD\" && git commit -m x");
    let (decision, reason) = decided(&hook(&w, &refused, Posture::Ask))?;
    assert_eq!(decision, "deny", "{reason}");
    assert!(reason.contains("rule commit"), "{reason}");
    // No rule here names commands: nothing to be undecided about.
    std::fs::remove_file(w.kb.join(".writfold/guards/commit.toml"))?;
    assert_eq!(decided(&hook(&w, &line, Posture::Deny))?.0, "allow");
    Ok(())
}
