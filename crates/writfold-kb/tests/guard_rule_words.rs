//! A rule's scope, told or doubted (#397, RFC
//! 2026-12-04-rule-scope-words-and-patterns): `command_has` and
//! `command_lacks` on a `commands` rule, one test per row of the RFC's
//! table, through `writfold kb hook pre-tool-use`; a word holding an
//! expansion is a doubt, which keeps the rule and is named in the refusal;
//! a redirection written apart is compared joined; and a trailing `*` in a
//! rule's `tools`. The keys are refused without `commands`, on a stop
//! rule, and with a blank in a word.
mod support;

use serde_json::{Value, json};
use std::path::Path;
use support::{NOW, TestResult, World, world};
use writfold_kb::guard::rule_check;
use writfold_kb::hook::{HookEnv, run};

fn put(path: &Path, text: &str) -> TestResult {
    std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
    std::fs::write(path, text)?;
    Ok(())
}

/// A `never` rule on `commands`, with `keys` added.
fn rule(w: &World, commands: &str, keys: &str) -> TestResult {
    let text = format!(
        "schema = \"writfold-guard-rule/1\"\nid = \"words\"\nevent = \"pre-tool-use\"\ncommands = [{commands}]\nrequire = [\"never\"]\naction = \"deny\"\n{keys}"
    );
    put(&w.kb.join(".writfold/guards/words.toml"), &text)
}

/// The hook's decision and reason for one call.
fn call(w: &World, tool: &str, input: Value) -> (String, String) {
    let e = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": input});
    let env = HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    };
    let out = run("pre-tool-use", &e.to_string(), &env);
    let v: Value = serde_json::from_str(&out.stdout).unwrap_or(Value::Null);
    let specific = &v["hookSpecificOutput"];
    let decision = specific["permissionDecision"].as_str().unwrap_or("pass");
    let reason = specific["permissionDecisionReason"].as_str().unwrap_or("");
    (decision.to_owned(), reason.to_owned())
}

fn bash(w: &World, line: &str) -> String {
    call(w, "Bash", json!({"command": line})).0
}

const HAS: &str = "command_has = [\"--force\", \"-f\"]\n";
const LACKS: &str = "command_lacks = [\"--dry-run\"]\n";

#[test]
fn told_absent_is_not_judged_and_a_listed_word_is() -> TestResult {
    let w = world(&[])?;
    rule(&w, "\"git push\"", HAS)?;
    let mut request = w.request(writfold_kb::Verb::Policy(writfold_kb::PolicyVerb::Show));
    request.cwd = w.code.clone();
    let (text, _) = w.run(&request)?;
    assert!(
        text.contains("pre-tool-use git push command_has=--force,-f requires never"),
        "kb policy shows the keys on the rule's row: {text}"
    );
    assert_eq!(bash(&w, "git push origin main"), "pass");
    assert_eq!(bash(&w, "git push --force origin main"), "deny");
    assert_eq!(bash(&w, "git push origin main -f"), "deny");
    rule(&w, "\"git push\"", LACKS)?;
    assert_eq!(bash(&w, "git push origin main"), "deny");
    assert_eq!(bash(&w, "git push --force origin main"), "deny");
    Ok(())
}

#[test]
fn a_value_form_is_the_word_and_another_word_is_not() -> TestResult {
    let w = world(&[])?;
    rule(&w, "\"git push\"", HAS)?;
    assert_eq!(bash(&w, "git push --force=now"), "deny");
    assert_eq!(bash(&w, "git push --force-with-lease"), "pass");
    assert_eq!(
        bash(&w, "git push -fu origin main"),
        "pass",
        "a cluster is another word"
    );
    rule(&w, "\"git push\"", LACKS)?;
    assert_eq!(bash(&w, "git push --force-with-lease"), "deny");
    assert_eq!(bash(&w, "git push -fu origin main"), "deny");
    Ok(())
}

#[test]
fn a_lacks_word_that_is_there_leaves_the_rule_out() -> TestResult {
    let w = world(&[])?;
    rule(&w, "\"git push\"", HAS)?;
    assert_eq!(bash(&w, "git push --dry-run"), "pass");
    rule(&w, "\"git push\"", LACKS)?;
    assert_eq!(bash(&w, "git push --dry-run"), "pass");
    assert_eq!(
        bash(&w, "git push --dry-run $FLAGS"),
        "pass",
        "plainly there"
    );
    Ok(())
}

#[test]
fn a_word_that_did_not_read_keeps_the_rule_and_is_named() -> TestResult {
    let w = world(&[])?;
    rule(&w, "\"git push\"", HAS)?;
    let (decision, reason) = call(
        &w,
        "Bash",
        json!({"command": "git push $FLAGS origin main"}),
    );
    assert_eq!(decision, "deny");
    assert!(
        reason.contains("cannot tell whether git push holds --force or -f: \"$FLAGS\" is not read"),
        "{reason}"
    );
    assert_eq!(bash(&w, "git push --dry-run $FLAGS"), "deny");
    rule(&w, "\"git push\"", LACKS)?;
    assert_eq!(bash(&w, "git push $FLAGS origin main"), "deny");
    Ok(())
}

#[test]
fn a_quoted_value_is_a_word() -> TestResult {
    let w = world(&[])?;
    rule(&w, "\"git commit\"", "command_has = [\"--force\"]\n")?;
    assert_eq!(bash(&w, "git commit -m \"--force\""), "deny");
    assert_eq!(bash(&w, "git commit -m \"force it\""), "pass");
    Ok(())
}

#[test]
fn a_redirection_written_apart_is_compared_joined() -> TestResult {
    let w = world(&[])?;
    rule(
        &w,
        "\"cat\", \"grep\", \"rg\"",
        "command_has = [\"2>/dev/null\"]\n",
    )?;
    assert_eq!(bash(&w, "grep x f 2>/dev/null"), "deny");
    assert_eq!(bash(&w, "grep x f 2> /dev/null"), "deny");
    assert_eq!(bash(&w, "grep x f"), "pass");
    assert_eq!(bash(&w, "grep x f >/dev/null"), "pass");
    Ok(())
}

#[test]
fn a_rule_without_the_keys_judges_as_before() -> TestResult {
    let w = world(&[])?;
    rule(&w, "\"git push\"", "")?;
    assert_eq!(bash(&w, "git push origin main"), "deny");
    assert_eq!(bash(&w, "git push $FLAGS"), "deny");
    assert_eq!(bash(&w, "git status"), "pass");
    Ok(())
}

#[test]
fn a_trailing_star_takes_a_tool_family() -> TestResult {
    let w = world(&[])?;
    let text = "schema = \"writfold-guard-rule/1\"\nid = \"forge\"\nevent = \"pre-tool-use\"\ntools = [\"mcp__forge__*\"]\nrequire = [\"never\"]\naction = \"deny\"\n";
    put(&w.kb.join(".writfold/guards/forge.toml"), text)?;
    assert_eq!(call(&w, "mcp__forge__post", json!({})).0, "deny");
    assert_eq!(call(&w, "mcp__forge__reply", json!({})).0, "deny");
    assert_eq!(call(&w, "mcp__forgery", json!({})).0, "pass");
    assert_eq!(call(&w, "Edit", json!({})).0, "pass");
    Ok(())
}

fn codes(text: &str) -> Vec<String> {
    let refused = rule_check::check(text, "r", ".writfold/guards/r.toml").err();
    refused
        .map(|r| r.diagnostics.iter().map(|d| d.code.to_string()).collect())
        .unwrap_or_default()
}

#[test]
fn the_keys_are_refused_where_they_mean_nothing() {
    let head = "schema = \"writfold-guard-rule/1\"\nid = \"r\"\n";
    let tools_only = format!(
        "{head}event = \"pre-tool-use\"\ntools = [\"Edit\"]\nrequire = [\"never\"]\naction = \"deny\"\ncommand_has = [\"-f\"]\n"
    );
    assert!(
        codes(&tools_only).contains(&"key.not-here".to_owned()),
        "{:?}",
        codes(&tools_only)
    );
    let stop =
        format!("{head}event = \"stop\"\nrequire = [\"step.met\"]\ncommand_lacks = [\"-n\"]\n");
    assert!(
        codes(&stop).contains(&"key.not-here".to_owned()),
        "{:?}",
        codes(&stop)
    );
    let blank = format!(
        "{head}event = \"pre-tool-use\"\ncommands = [\"git push\"]\nrequire = [\"never\"]\naction = \"deny\"\ncommand_has = [\"--force now\"]\n"
    );
    assert!(
        codes(&blank).contains(&"value.form".to_owned()),
        "{:?}",
        codes(&blank)
    );
    let inner = format!(
        "{head}event = \"pre-tool-use\"\ntools = [\"mcp__*__post\"]\nrequire = [\"never\"]\naction = \"deny\"\n"
    );
    assert!(
        codes(&inner).contains(&"value.form".to_owned()),
        "{:?}",
        codes(&inner)
    );
}

/// #715: `--flag=value` is a doubt about the listed word, not the word:
/// the rule is kept and the refusal says why; a listed entry may carry its
/// value and then names exactly that word; the bare word is still told.
#[test]
fn a_valued_flag_keeps_the_rule_and_an_entry_may_carry_its_value() -> TestResult {
    let w = world(&[])?;
    rule(&w, "\"gh pr create\"", "command_lacks = [\"--draft\"]\n")?;
    let (decision, reason) = call(&w, "Bash", json!({"command": "gh pr create --draft=false"}));
    assert_eq!(decision, "deny", "{reason}");
    assert!(
        reason.contains(
            "cannot tell whether gh pr create holds --draft: \"--draft=false\" has a value"
        ),
        "{reason}"
    );
    assert_eq!(
        bash(&w, "gh pr create --draft"),
        "pass",
        "the bare word is told"
    );
    assert_eq!(bash(&w, "gh pr create"), "deny");
    rule(
        &w,
        "\"gh pr create\"",
        "command_lacks = [\"--draft=true\"]\n",
    )?;
    assert_eq!(
        bash(&w, "gh pr create --draft=true"),
        "pass",
        "exactly that word"
    );
    assert_eq!(bash(&w, "gh pr create --draft=false"), "deny");
    Ok(())
}

#[test]
fn the_flag_that_introduces_a_read_through_member_is_a_word_of_the_runner() -> TestResult {
    let w = world(&[])?;
    // One wrapper each: a shell's `-c` and `find -exec` (#818).
    rule(&w, "\"bash\", \"sh\"", "command_has = [\"-c\"]\n")?;
    for line in ["bash -c 'cat a'", "sh -c cat", "bash -l -c 'cat a; cat b'"] {
        assert_eq!(bash(&w, line), "deny", "{line}");
    }
    for line in ["bash script.sh", "cat a"] {
        assert_ne!(bash(&w, line), "deny", "{line}");
    }
    rule(&w, "\"find\"", "command_has = [\"-exec\", \"-execdir\"]\n")?;
    for line in ["find . -exec ls {} ;", "find x -execdir y", "find x -exec"] {
        assert_eq!(bash(&w, line), "deny", "{line}");
    }
    for line in ["find . -name x", "ls"] {
        assert_ne!(bash(&w, line), "deny", "{line}");
    }
    // The member is judged as well.
    rule(&w, "\"git push\"", "")?;
    assert_eq!(bash(&w, "bash -c 'git push'"), "deny");
    assert_eq!(bash(&w, "find . -exec git push ;"), "deny");
    Ok(())
}
