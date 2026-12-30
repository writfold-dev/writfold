//! The prompt site's lookup (#473): off by default, a lookup the host
//! records as a shell call, and a stop rule that requires `saw:shell:
//! writfold kb find` met by it. The matcher itself is tested with the
//! plugin's hook (`core_under_claude_code`).
use super::*;

const ASK_FIRST: &str = "schema = \"writfold-guard-rule/1\"\nid = \"ask-first\"\nevent = \"stop\"\nrequire = [\"saw:shell:writfold kb find\"]\naction = \"block\"\nlimit = 1\n";

fn submit(policy: &mut CorePolicy, prompt: &str) -> Verdict {
    policy.consult(Asked {
        site: Site::PromptSubmit,
        agent: AgentId::MAIN,
        call: None,
        outcome: None,
        said: Some(prompt),
    })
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

fn lines(policy: &CorePolicy) -> TestResult<Vec<Value>> {
    let path = ledger::path(&policy.ws, &policy.session).ok_or("no ledger path")?;
    Ok(std::fs::read_to_string(path)?
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect())
}

#[test]
fn the_lookup_is_off_unless_it_is_switched_on() -> TestResult {
    let (_dir, at) = kb("lookup-off")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let out = submit(&mut policy, "tell me about harbor-api");
    assert_eq!(out.decision, Decision::Pass);
    assert!(out.injected.iter().all(|row| row.source != "prompt-lookup"));
    assert!(
        lines(&policy)?.iter().all(|l| l["tool"] != "prompt-lookup"),
        "nothing was recorded"
    );
    Ok(())
}

#[test]
fn a_lookup_is_injected_marked_and_recorded_as_a_call_by_the_host() -> TestResult {
    let (_dir, at) = kb("lookup-on")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    policy.lookup = 3;
    // A loaded host must not cut the lookup short: these tests are about
    // what it records, not how fast it is.
    policy.lookup_budget = std::time::Duration::from_secs(60);
    let out = submit(&mut policy, "tell me about harbor-api");
    let row = out
        .injected
        .iter()
        .find(|row| row.source == "prompt-lookup")
        .ok_or("no lookup row")?;
    assert!(row.text.contains("lookup results"), "{}", row.text);
    assert!(
        row.text.contains("the KB has nothing for: harbor-api"),
        "{}",
        row.text
    );
    let seen = lines(&policy)?;
    let call = seen
        .iter()
        .find(|l| l["tool"] == "prompt-lookup")
        .ok_or("the lookup was not recorded")?;
    assert_eq!(call["kind"], "shell");
    assert_eq!(call["subject"], "writfold kb find harbor-api");
    assert_eq!(call["actor_type"], "host");
    Ok(())
}

#[test]
fn the_lookup_meets_a_rule_that_requires_a_kb_find() -> TestResult {
    let (_dir, at) = kb("lookup-saw")?;
    std::fs::write(at.join(".writfold/guards/ask-first.toml"), ASK_FIRST)?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    assert_eq!(stop(&mut policy).decision, Decision::Deny, "owed before");
    policy.lookup = 3;
    // A loaded host must not cut the lookup short: these tests are about
    // what it records, not how fast it is.
    policy.lookup_budget = std::time::Duration::from_secs(60);
    submit(&mut policy, "tell me about harbor-api");
    assert_eq!(
        stop(&mut policy).decision,
        Decision::Pass,
        "met by the lookup"
    );
    Ok(())
}

#[test]
fn a_prompt_with_nothing_to_look_up_injects_nothing() -> TestResult {
    let (_dir, at) = kb("lookup-quiet")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    policy.lookup = 3;
    // A loaded host must not cut the lookup short: these tests are about
    // what it records, not how fast it is.
    policy.lookup_budget = std::time::Duration::from_secs(60);
    let out = submit(&mut policy, "ok go");
    assert!(out.injected.iter().all(|row| row.source != "prompt-lookup"));
    Ok(())
}

/// What the footer shows is what Core says is owed, read again after a
/// call settles: the same next step the stop site names, spending no
/// block; a call that settled but met nothing leaves it owed, and a rule
/// that is met stops being owed.
#[test]
fn owes_reads_what_the_stop_would_name_and_spends_nothing() -> TestResult {
    let (_dir, at) = kb("owes")?;
    std::fs::write(at.join(".writfold/guards/ask-first.toml"), ASK_FIRST)?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    for _ in 0..5 {
        assert_eq!(
            policy.owes(AgentId::MAIN),
            Some(Some("writfold kb find".to_owned()))
        );
    }
    // The stop, after five readings, says what a stop that was never
    // preceded by one says: asking spent nothing.
    let stopped = stop(&mut policy);
    assert_eq!(stopped.fix.as_deref(), Some("writfold kb find"));
    let (_dir, fresh_at) = kb("owes-fresh")?;
    std::fs::write(fresh_at.join(".writfold/guards/ask-first.toml"), ASK_FIRST)?;
    let mut fresh = CorePolicy::open(&fresh_at, &fresh_at, "s1", None)?;
    let first = stop(&mut fresh);
    assert_eq!(
        stopped.reason.replace(at.to_str().unwrap_or(""), ""),
        first.reason.replace(fresh_at.to_str().unwrap_or(""), "")
    );
    // A call settled and exited 0, but it was not what the rule requires.
    let call = Call {
        net: false,
        shows: Vec::new(),
        commit: None,
        id: writfold_harness::id::CallId(1),
        agent: AgentId::MAIN,
        tool: "read".into(),
        kind: Kind::Read,
        subject: "src/a.rs".into(),
        args: String::new(),
    };
    let outcome = Outcome {
        pictures: Vec::new(),
        did: Vec::new(),
        status: Status::Ok,
        text: "ok".into(),
        receipt: writfold_harness::tool::Receipt {
            record: None,
            source: None,
            coverage: writfold_harness::tool::Coverage::Whole,
            lines: None,
        },
    };
    policy.consult(Asked {
        site: Site::PostTool,
        agent: AgentId::MAIN,
        call: Some(&call),
        outcome: Some(&outcome),
        said: None,
    });
    assert_eq!(
        policy.owes(AgentId::MAIN),
        Some(Some("writfold kb find".to_owned())),
        "a settled call that met nothing leaves the step owed"
    );
    // The rule is met by a find the host records.
    policy.lookup = 3;
    // A loaded host must not cut the lookup short: these tests are about
    // what it records, not how fast it is.
    policy.lookup_budget = std::time::Duration::from_secs(60);
    submit(&mut policy, "tell me about harbor-api");
    assert_eq!(policy.owes(AgentId::MAIN), Some(None));
    Ok(())
}
