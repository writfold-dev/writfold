//! The stop site is told which of the agent's tasks run (#989): a rule
//! that requires `tasks.ended` refuses the turn's end and names them.
use super::*;

const ENDED: &str = "schema = \"writfold-guard-rule/1\"\nid = \"no-server-left\"\nevent = \"stop\"\nrequire = [\"tasks.ended\"]\naction = \"block\"\nlimit = 2\n";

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
fn a_stop_is_refused_while_a_task_runs_and_passes_when_none_does() -> TestResult {
    let (_dir, at) = kb("running-tasks")?;
    std::fs::write(at.join(".writfold/guards/no-server-left.toml"), ENDED)?;
    let mut policy = CorePolicy::open(&at, &at, "s1", Some(1_800_000_000))?;
    policy.running(AgentId::MAIN, &[1, 3]);
    let refused = stop(&mut policy);
    assert_eq!(refused.decision, Decision::Deny, "{}", refused.reason);
    let why = &refused.reason;
    assert!(why.contains("task.running:1, task.running:3"), "{why}");
    // The same is owed after a call, before any stop is tried.
    let owed = policy.owes(AgentId::MAIN).flatten().unwrap_or_default();
    assert!(owed.contains("task.running:1"), "{owed}");
    policy.running(AgentId::MAIN, &[]);
    assert_eq!(policy.owes(AgentId::MAIN), Some(None));
    assert_eq!(stop(&mut policy).decision, Decision::Pass);
    Ok(())
}
