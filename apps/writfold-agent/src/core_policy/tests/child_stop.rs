//! A stop rule with `agents` is judged at the end of a child's turn in the
//! harness (#725, RFC 2026-12-19-child-start-and-stop): by the profile the
//! child was spawned with; a rule without `agents` is the main agent's
//! only; a child's stop is not the main conversation's checkpoint draft;
//! `owes` asks it as the child.
use super::*;

const WORKER: &str = "schema = \"writfold-guard-rule/1\"\nid = \"worker-clean\"\nevent = \"stop\"\nagents = [\"worker\"]\nrequire = [\"saw:shell:cargo test\"]\naction = \"block\"\nlimit = 2\n";
const MAIN: &str = "schema = \"writfold-guard-rule/1\"\nid = \"main-clean\"\nevent = \"stop\"\nrequire = [\"saw:shell:cargo fmt\"]\naction = \"block\"\nlimit = 1\n";

fn stop_of(policy: &mut CorePolicy, agent: u32) -> Verdict {
    policy.consult(Asked {
        site: Site::Stop,
        agent: AgentId(agent),
        call: None,
        outcome: None,
        said: Some("Done."),
    })
}

fn with(
    name: &str,
    rules: &[(&str, &str)],
) -> TestResult<(writfold_runtime::testdir::Dir, CorePolicy)> {
    let (dir, at) = kb(name)?;
    for (id, text) in rules {
        std::fs::write(at.join(format!(".writfold/guards/{id}.toml")), text)?;
    }
    let policy = CorePolicy::open(&at, &at, "s1", Some(1_800_000_000))?;
    Ok((dir, policy))
}

#[test]
fn a_childs_stop_is_judged_by_its_profile() -> TestResult {
    let (_dir, mut policy) = with("child-stop", &[("worker-clean", WORKER)])?;
    policy.started(AgentId(1), "worker");
    policy.started(AgentId(2), "reviewer");
    let worker = stop_of(&mut policy, 1);
    assert_eq!(worker.decision, Decision::Deny, "{}", worker.reason);
    assert!(worker.reason.contains("cargo test"), "{}", worker.reason);
    assert_eq!(stop_of(&mut policy, 2).decision, Decision::Pass);
    assert_eq!(stop_of(&mut policy, 0).decision, Decision::Pass, "main");
    Ok(())
}

#[test]
fn a_rule_without_agents_is_the_main_agents_only() -> TestResult {
    let (_dir, mut policy) = with("child-stop-main", &[("main-clean", MAIN)])?;
    policy.started(AgentId(1), "worker");
    assert_eq!(stop_of(&mut policy, 1).decision, Decision::Pass);
    assert_eq!(stop_of(&mut policy, 0).decision, Decision::Deny);
    Ok(())
}

#[test]
fn owes_is_asked_as_the_child() -> TestResult {
    let (_dir, mut policy) = with("child-owes", &[("worker-clean", WORKER)])?;
    policy.started(AgentId(1), "worker");
    policy.started(AgentId(2), "reviewer");
    assert!(matches!(policy.owes(AgentId(1)), Some(Some(_))));
    assert_eq!(policy.owes(AgentId(2)), Some(None));
    assert_eq!(policy.owes(AgentId::MAIN), Some(None));
    Ok(())
}
