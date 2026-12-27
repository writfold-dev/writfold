//! A member nobody read (#715, #725, RFC 2026-12-19-opaque-members-and-
//! valued-words): where a rule names commands, a `run` whose command line
//! has a member the guard cannot read (`bash -c "$CMD"`) is undecided at
//! `pre-tool`, which the harness's closed sites deny with the member named.
//! The fixture row of `guard_posture` for the hook, here for the harness;
//! the harness has no `open` posture, so that row has no counterpart.
use super::*;

const COMMIT: &str = "schema = \"writfold-guard-rule/1\"\nid = \"commit\"\nevent = \"pre-tool-use\"\ncommands = [\"git commit\"]\nrequire = [\"run.current\"]\naction = \"deny\"\n";

fn pre(policy: &mut CorePolicy, n: u64, line: &str) -> Verdict {
    ask(policy, Site::PreTool, &call(n, "run", Kind::Shell, line))
}

#[test]
fn a_member_nobody_read_is_denied_with_the_member_named() -> TestResult {
    let (_dir, at) = kb("members")?;
    std::fs::write(at.join(".writfold/guards/commit.toml"), COMMIT)?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let unread = pre(&mut policy, 1, "bash -c \"$CMD\"");
    assert_eq!(unread.decision, Decision::Deny);
    assert!(
        unread
            .reason
            .contains("not decided: bash -c $CMD runs its arguments, and rules here name commands"),
        "{}",
        unread.reason
    );
    // Read through, nothing is left: judged as written, and no rule takes it.
    assert_eq!(
        pre(&mut policy, 2, "bash -c 'git status'").decision,
        Decision::Pass
    );
    // A rule's own refusal is kept whatever else was left.
    let refused = pre(&mut policy, 3, "bash -c \"$CMD\" && git commit -m x");
    assert_eq!(refused.decision, Decision::Deny);
    assert!(refused.reason.contains("commit"), "{}", refused.reason);
    Ok(())
}

#[test]
fn the_harness_and_the_hook_deny_the_same_member() -> TestResult {
    let (_dir, at) = kb("members-parity")?;
    std::fs::write(at.join(".writfold/guards/commit.toml"), COMMIT)?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let harness = pre(&mut policy, 1, "bash -c \"$CMD\"");
    let hook = checked(&at, "shell", "bash -c \"$CMD\"", "run");
    assert_eq!(
        (harness.decision.word(), hook),
        (Decision::Deny, Decision::Deny)
    );
    Ok(())
}

#[test]
fn with_no_rule_that_names_commands_nothing_is_undecided() -> TestResult {
    let (_dir, at) = kb("members-none")?;
    std::fs::remove_file(at.join(".writfold/guards/no-push.toml"))?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    assert_eq!(
        pre(&mut policy, 1, "bash -c \"$CMD\"").decision,
        Decision::Pass
    );
    Ok(())
}
