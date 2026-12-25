//! Session start, skill loads and skills a call owes (#466).
use super::*;
use serde_json::json;
use writfold_harness::tool::Allowed;
use writfold_harness::tool::{Status, Tool};

const REVIEW: &str = "schema = \"writfold-skill/1\"\nid = \"review\"\nplan = \"rev\"\ninstructions = \"Read the diff, then record each finding.\\n\"\n";
const NOTES: &str =
    "schema = \"writfold-skill/1\"\nid = \"notes\"\ninstructions = \"Keep notes.\\n\"\n";
const REV: &str = "schema = \"writfold-plan/1\"\nname = \"rev\"\nsteps = [\"look:\"]\n";
const SKILL_FIRST: &str = "schema = \"writfold-guard-rule/1\"\nid = \"review-first\"\nevent = \"pre-tool-use\"\ntools = [\"read\"]\npaths = [\"lib/**\"]\nrequire = [\"saw:skill:notes\"]\naction = \"deny\"\n";
const AT: i64 = 1_800_000_000;

/// The fixture KB with two skills, a plan template and a rule that owes a
/// skill before `lib/` is read.
pub(super) fn with_skills(name: &str) -> TestResult<(writfold_runtime::testdir::Dir, PathBuf)> {
    let (dir, at) = kb(name)?;
    std::fs::create_dir_all(at.join(".writfold/skills"))?;
    std::fs::create_dir_all(at.join(".writfold/plans"))?;
    std::fs::create_dir_all(at.join("lib"))?;
    std::fs::write(at.join(".writfold/skills/review.toml"), REVIEW)?;
    std::fs::write(at.join(".writfold/skills/notes.toml"), NOTES)?;
    std::fs::write(at.join(".writfold/plans/rev.toml"), REV)?;
    std::fs::write(at.join(".writfold/guards/review-first.toml"), SKILL_FIRST)?;
    std::fs::write(at.join("lib/b.rs"), "fn b() {}\n")?;
    let git = |args: &[&str]| Process::new("git").arg("-C").arg(&at).args(args).status();
    let made = git(&["add", "-A"])?.success()
        && git(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-qm",
            "fixture",
        ])?
        .success();
    if !made {
        return Err("the fixture could not be committed".into());
    }
    Ok((dir, at))
}

/// A permit that holds the plan, as the session's own agent has it.
fn with_plan() -> Allowed {
    let mut allowed = Allowed::none();
    let plan = writfold_harness::wants::Want::tree(writfold_harness::wants::Act::Plan);
    allowed.held.push(plan);
    allowed
}

fn prompt(policy: &mut CorePolicy) -> Verdict {
    policy.consult(Asked {
        site: Site::PromptSubmit,
        agent: AgentId::MAIN,
        call: None,
        outcome: None,
        said: None,
    })
}

fn ledger_kinds(policy: &CorePolicy) -> TestResult<Vec<String>> {
    let path = ledger::path(&policy.ws, &policy.session).ok_or("no ledger path")?;
    let text = std::fs::read_to_string(path)?;
    Ok(text
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter_map(|line| line["kind"].as_str().map(str::to_owned))
        .collect())
}

#[test]
fn session_start_injects_what_the_hook_prints_and_opens_the_ledger() -> TestResult {
    let (_dir, at) = with_skills("start")?;
    let input = json!({"hook_event_name": "SessionStart", "session_id": "s1",
        "cwd": at.display().to_string(), "source": "startup"});
    let env = HookEnv {
        kb: Some(at.clone()),
        cwd: at.clone(),
        now: Some(AT),
        home: std::env::var_os("HOME").map(PathBuf::from),
    };
    // Built here, not by a first hook call: both packets read it fresh.
    indexed(&at)?;
    let hook = writfold_kb::hook::run("session-start", &input.to_string(), &env);
    let printed = skill_sites::start_packet(&hook.stdout).ok_or("the hook printed no packet")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", Some(AT))?;
    let started = prompt(&mut policy);
    assert_eq!(started.decision, Decision::Pass);
    let texts: Vec<&str> = started
        .injected
        .iter()
        .map(|row| row.text.as_str())
        .collect();
    // The hook's packet, then when to draft a report (#889).
    let wanted = format!("{printed}\n{}", skill_sites::REPORTING);
    assert_eq!(texts, [wanted.as_str()]);
    assert!(started.injected.iter().all(|row| row.required));
    let path = ledger::path(&policy.ws, "s1").ok_or("no ledger path")?;
    assert!(path.is_file(), "{} was not opened", path.display());
    assert!(prompt(&mut policy).injected.is_empty(), "injected twice");
    Ok(())
}

#[test]
fn a_declared_skill_loads_with_its_digest_and_splices_its_plan_once() -> TestResult {
    let (_dir, at) = with_skills("load")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", Some(AT))?;
    let made = policy.skill.kb.run(
        &call(
            90,
            "kb",
            Kind::Kb,
            "checkpoint --new-run --project p --task t --note n",
        ),
        &Allowed::none(),
        &mut |_| {},
    );
    let run = made
        .text
        .split_whitespace()
        .nth(1)
        .ok_or("no run id")?
        .to_owned();
    let here = policy.skill.kb.run(
        &call(91, "kb", Kind::Kb, &format!("resume {run} --here")),
        &Allowed::none(),
        &mut |_| {},
    );
    assert_eq!(here.status, Status::Ok, "{}", here.text);
    let load = call(1, "skill", Kind::Skill, "review");
    assert_eq!(
        ask(&mut policy, Site::SkillLoad, &load).decision,
        Decision::Pass
    );
    let done = policy.skill.run(&load, &with_plan(), &mut |_| {});
    assert_eq!(done.status, Status::Ok, "{}", done.text);
    let digest = writfold_kb::write::atomic::digest(b"Read the diff, then record each finding.\n");
    assert!(
        done.text
            .starts_with("Read the diff, then record each finding.\n# skill=review digest=")
    );
    assert!(done.text.contains(&digest), "{}", done.text);
    assert!(done.text.contains("# plan rev:"), "{}", done.text);
    let recorded = policy.consult(Asked {
        site: Site::PostTool,
        agent: AgentId::MAIN,
        call: Some(&load),
        outcome: Some(&done),
        said: None,
    });
    assert!(recorded.record.is_some());
    assert_eq!(ledger_kinds(&policy)?, ["skill"]);
    let again = policy.skill.run(&load, &with_plan(), &mut |_| {});
    assert!(again.text.contains("nothing written"), "{}", again.text);
    Ok(())
}

/// A splice changes the plan, which a child has no right to: it is given
/// the text, whether it calls `skill` or the harness loads it at its start
/// (#1487).
#[test]
fn a_childs_load_leaves_the_plan() -> TestResult {
    let (_dir, at) = with_skills("child")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", Some(AT))?;
    let made = policy.skill.kb.run(
        &call(
            90,
            "kb",
            Kind::Kb,
            "checkpoint --new-run --project p --task t --note n",
        ),
        &Allowed::none(),
        &mut |_| {},
    );
    let run = made
        .text
        .split_whitespace()
        .nth(1)
        .ok_or("no run id")?
        .to_owned();
    policy.skill.kb.run(
        &call(91, "kb", Kind::Kb, &format!("resume {run} --here")),
        &Allowed::none(),
        &mut |_| {},
    );
    let splices = |policy: &CorePolicy| {
        let status = policy.skill.kb.run(
            &call(92, "kb", Kind::Kb, &format!("plan status --run {run}")),
            &Allowed::none(),
            &mut |_| {},
        );
        status.text.matches("look").count()
    };
    let load = call(1, "skill", Kind::Skill, "review");
    let own = policy.skill.run(&load, &Allowed::none(), &mut |_| {});
    assert_eq!(own.status, Status::Ok, "{}", own.text);
    assert!(own.text.starts_with("Read the diff"), "{}", own.text);
    assert!(own.text.contains("# plan rev: not spliced"), "{}", own.text);
    policy.loaded(AgentId(1), "review")?;
    assert_eq!(splices(&policy), 0, "a child's load changed the plan");
    policy.loaded(AgentId::MAIN, "review")?;
    assert_eq!(splices(&policy), 1);
    Ok(())
}

#[test]
fn an_undeclared_skill_is_refused_with_the_declared_ones() -> TestResult {
    let (_dir, at) = with_skills("undeclared")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", Some(AT))?;
    let refused = ask(
        &mut policy,
        Site::SkillLoad,
        &call(1, "skill", Kind::Skill, "deploy"),
    );
    assert_eq!(refused.decision, Decision::Deny);
    assert_eq!(
        refused.reason,
        "skill deploy is not declared; declared skills: notes, review"
    );
    assert_eq!(refused.fix.as_deref(), Some("skill notes"));
    Ok(())
}

#[test]
fn an_owed_skill_is_loaded_by_the_host_and_the_call_refused_once() -> TestResult {
    let (_dir, at) = with_skills("owed")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", Some(AT))?;
    let read = call(1, "read", Kind::Read, "lib/b.rs");
    let first = ask(&mut policy, Site::PreTool, &read);
    assert_eq!(first.decision, Decision::Deny);
    assert!(
        first.reason.contains("owes the skill notes"),
        "{}",
        first.reason
    );
    let sources: Vec<&str> = first
        .injected
        .iter()
        .map(|row| row.source.as_str())
        .collect();
    assert_eq!(sources, ["skill:notes"]);
    assert!(
        first.injected[0]
            .text
            .starts_with("Keep notes.\n# skill=notes digest=")
    );
    assert_eq!(ledger_kinds(&policy)?, ["skill"]);
    let retried = ask(&mut policy, Site::PreTool, &read);
    assert_eq!(retried.decision, Decision::Pass, "{}", retried.reason);
    Ok(())
}

#[test]
fn a_rule_that_owes_more_than_a_skill_is_not_satisfied_by_the_host() -> TestResult {
    let (_dir, at) = with_skills("mixed")?;
    let mixed = SKILL_FIRST.replace("[\"saw:skill:notes\"]", "[\"saw:skill:notes\", \"never\"]");
    std::fs::write(at.join(".writfold/guards/review-first.toml"), mixed)?;
    let mut policy = CorePolicy::open(&at, &at, "s1", Some(AT))?;
    let refused = ask(
        &mut policy,
        Site::PreTool,
        &call(1, "read", Kind::Read, "lib/b.rs"),
    );
    assert_eq!(refused.decision, Decision::Deny);
    assert!(refused.injected.is_empty());
    assert!(ledger::path(&policy.ws, "s1").is_none_or(|path| !path.exists()));
    Ok(())
}

#[test]
fn required_rows_are_injected_again_after_a_cut() -> TestResult {
    let (_dir, at) = with_skills("compact")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", Some(AT))?;
    prompt(&mut policy);
    ask(
        &mut policy,
        Site::PreTool,
        &call(1, "read", Kind::Read, "lib/b.rs"),
    );
    // What the model had read is credit for an edit; after the cut it is not.
    let file = at.join("lib/b.rs");
    policy.seen.wrote(AgentId::MAIN, &file, vec![1], vec![1]);
    assert!(policy.seen.read(AgentId::MAIN, &file).is_some());
    let pre = policy.consult(Asked {
        site: Site::PreCompact,
        agent: AgentId::MAIN,
        call: None,
        outcome: None,
        said: None,
    });
    assert_eq!(pre.decision, Decision::Pass, "{}", pre.reason);
    let cut = policy.consult(Asked {
        site: Site::PostCompact,
        agent: AgentId::MAIN,
        call: None,
        outcome: None,
        said: None,
    });
    let sources: Vec<&str> = cut.injected.iter().map(|row| row.source.as_str()).collect();
    assert_eq!(sources, ["session-start", "skill:notes"]);
    assert!(
        policy.seen.read(AgentId::MAIN, &file).is_none(),
        "no read stands as credit after a cut"
    );
    Ok(())
}

#[test]
fn a_policy_that_cannot_be_read_starts_no_session() -> TestResult {
    let (_dir, at) = with_skills("broken")?;
    std::fs::write(
        at.join(".writfold/guards/broken.toml"),
        "schema = \"writfold-guard-rule/1\"\nid = \"broken\"\n",
    )?;
    let Err(why) = CorePolicy::open(&at, &at, "s1", Some(AT)) else {
        return Err("a broken policy opened".into());
    };
    assert!(
        why.starts_with("the session cannot start: the policy cannot be read"),
        "{why}"
    );
    assert!(why.ends_with("next: writfold kb lint"), "{why}");
    Ok(())
}

/// A skill call that came back with an error is not a load (#723): the
/// ledger names the call as a plain tool call, so a rule that owes the
/// skill still refuses the call it guards.
#[test]
fn a_skill_call_that_failed_does_not_meet_the_skill_a_rule_owes() -> TestResult {
    let (_dir, at) = with_skills("failed-load")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", Some(AT))?;
    let load = call(1, "skill", Kind::Skill, "notes");
    let failed = Outcome {
        did: Vec::new(),
        status: Status::Error,
        text: "the skill could not be read".into(),
        receipt: writfold_harness::tool::Receipt {
            record: None,
            source: None,
            coverage: writfold_harness::tool::Coverage::Unknown,
            lines: None,
        },
    };
    policy.consult(Asked {
        site: Site::PostTool,
        agent: AgentId::MAIN,
        call: Some(&load),
        outcome: Some(&failed),
        said: None,
    });
    assert_eq!(ledger_kinds(&policy)?, ["tool"], "a failed load is no load");
    let read = ask(
        &mut policy,
        Site::PreTool,
        &call(2, "read", Kind::Read, "lib/b.rs"),
    );
    assert_eq!(read.decision, Decision::Deny, "{}", read.reason);
    assert!(
        read.reason.contains("owes the skill notes"),
        "{}",
        read.reason
    );
    Ok(())
}
