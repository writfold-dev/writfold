//! A lapsed audit rule enforces at the harness's sites (#725, RFC
//! 2026-12-19-audit-ends): `mode_at` is asked with the harness's own clock
//! (`CorePolicy::open`'s `now`), at `pre-tool` and at `stop`, as under Claude
//! Code's hook. The clock below is 2027-01-15 08:00 UTC.
use super::*;

const AT: i64 = 1_800_000_000;
const ASK_FIRST: &str = "schema = \"writfold-guard-rule/1\"\nid = \"ask-first\"\nevent = \"stop\"\nrequire = [\"saw:shell:writfold kb find\"]\naction = \"block\"\nlimit = 1\n";

fn audit(until: &str) -> String {
    format!("{NO_PUSH}mode = \"audit\"\naudit_until = \"{until}\"\n")
}

fn gate(policy: &mut CorePolicy) -> Verdict {
    ask(
        policy,
        Site::PreTool,
        &call(1, "kb", Kind::Kb, "gate run unit"),
    )
}

fn stop(policy: &mut CorePolicy) -> Verdict {
    policy.consult(Asked {
        site: Site::Stop,
        agent: AgentId::MAIN,
        call: None,
        outcome: None,
        said: Some("Done."),
    })
}

#[test]
fn a_pre_tool_audit_rule_enforces_the_day_after_its_end() -> TestResult {
    let (_dir, at) = kb("audit-pre")?;
    let rule = at.join(".writfold/guards/no-push.toml");
    std::fs::write(&rule, audit("2027-01-15"))?;
    let mut policy = CorePolicy::open(&at, &at, "s1", Some(AT))?;
    assert_eq!(gate(&mut policy).decision, Decision::Pass, "its last day");
    drop(policy);
    std::fs::write(&rule, audit("2027-01-14"))?;
    let mut policy = CorePolicy::open(&at, &at, "s1", Some(AT))?;
    let lapsed = gate(&mut policy);
    assert_eq!(lapsed.decision, Decision::Deny, "{}", lapsed.reason);
    assert!(
        lapsed
            .reason
            .contains("audit ended on 2027-01-14; this rule now enforces"),
        "{}",
        lapsed.reason
    );
    Ok(())
}

#[test]
fn a_stop_audit_rule_enforces_the_day_after_its_end() -> TestResult {
    let (_dir, at) = kb("audit-stop")?;
    let rule = at.join(".writfold/guards/ask-first.toml");
    std::fs::write(
        &rule,
        format!("{ASK_FIRST}mode = \"audit\"\naudit_until = \"2027-01-15\"\n"),
    )?;
    let mut policy = CorePolicy::open(&at, &at, "s1", Some(AT))?;
    assert_eq!(stop(&mut policy).decision, Decision::Pass, "its last day");
    drop(policy);
    std::fs::write(
        &rule,
        format!("{ASK_FIRST}mode = \"audit\"\naudit_until = \"2027-01-14\"\n"),
    )?;
    let mut policy = CorePolicy::open(&at, &at, "s2", Some(AT))?;
    let lapsed = stop(&mut policy);
    assert_eq!(lapsed.decision, Decision::Deny, "{}", lapsed.reason);
    assert!(
        lapsed.reason.contains("audit ended on 2027-01-14"),
        "{}",
        lapsed.reason
    );
    Ok(())
}
