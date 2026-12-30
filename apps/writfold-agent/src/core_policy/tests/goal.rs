//! The goal at the sites (#1600): one more requirement on the main agent's
//! stop, the command's witness, the operator's pick and a rule's refusal.
use super::*;
use crate::goal::{Happened, How, claim};
use writfold_harness::{
    did::Did,
    event::Event,
    id::RequestId,
    question::Choice,
    tool::{Receipt, Status},
};
use writfold_harness_view::goal::Stated;

fn stop(policy: &mut CorePolicy, agent: u32) -> Verdict {
    policy.consult(Asked {
        site: Site::Stop,
        agent: AgentId(agent),
        call: None,
        outcome: None,
        said: Some("Done."),
    })
}

fn outcome(status: Status, text: &str, source: Option<&str>) -> Outcome {
    Outcome {
        pictures: Vec::new(),
        did: vec![Did::Answered],
        status,
        text: text.into(),
        receipt: Receipt {
            record: None,
            source: source.map(str::to_owned),
            coverage: Coverage::Whole,
            lines: None,
        },
    }
}

fn returned(policy: &mut CorePolicy, call: &Call, done: &Outcome) {
    let verdict = policy.consult(Asked {
        site: Site::PostTool,
        agent: AgentId::MAIN,
        call: Some(call),
        outcome: Some(done),
        said: None,
    });
    assert_eq!(verdict.decision, Decision::Pass, "{}", verdict.reason);
}

fn run(policy: &mut CorePolicy, id: u64, line: &str, exit: i32) {
    // As `run` answers: a command that ran to its end is `Ok` whatever it
    // exited with. Its words say it passed.
    let mut done = outcome(Status::Ok, "out\nexit 0\n", None);
    done.did = vec![Did::Exit(Some(exit))];
    returned(policy, &call(id, "run", Kind::Shell, line), &done);
}

fn goal(words: &str, until: Option<&str>) -> Stated {
    Stated {
        words: words.into(),
        until: until.map(str::to_owned),
        ..Stated::default()
    }
}

/// The claim of call `id`, answered with `choice` at request `id`, as the
/// engine's event and the call's result have it.
fn answered(policy: &mut CorePolicy, id: u64, choice: &Choice) {
    let mut asked = call(id, "ask", Kind::Ask, "all are merged");
    asked.args = claim("all are merged").encode();
    policy.goal.applied(&Event::OperatorChose {
        request: RequestId(id),
        choice: choice.clone(),
    });
    let text = claim("all are merged").result(choice, id);
    let source = format!("operator:ask#{id}");
    returned(policy, &asked, &outcome(Status::Ok, &text, Some(&source)));
}

fn why(verdict: &Verdict) -> &str {
    (verdict.parts.as_ref()).map_or("", |parts| parts.owes.as_deref().unwrap_or_default())
}

#[test]
fn only_the_operators_yes_ends_a_goal_in_words_and_a_child_owes_none() -> TestResult {
    let (_dir, at) = kb("goal-words")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    assert_eq!(stop(&mut policy, 0).decision, Decision::Pass, "no goal");
    policy.goal.set(goal("these are merged", None), false);
    let refused = stop(&mut policy, 0);
    assert_eq!(refused.decision, Decision::Deny);
    assert_eq!(refused.reason, "the goal is open: these are merged");
    assert_eq!(stop(&mut policy, 1).decision, Decision::Pass, "a child");

    // A plain question's first pick, whatever its words, ends nothing.
    let mut plain = call(1, "ask", Kind::Ask, "Is it done?");
    let mut question = claim("Is it done?");
    question.claim = false;
    plain.args = question.encode();
    policy.goal.applied(&Event::OperatorChose {
        request: RequestId(1),
        choice: Choice::Picks(vec![1]),
    });
    let text = question.result(&Choice::Picks(vec![1]), 1);
    returned(
        &mut policy,
        &plain,
        &outcome(Status::Ok, &text, Some("operator:ask#1")),
    );
    assert_eq!(stop(&mut policy, 0).decision, Decision::Deny);

    for (id, choice) in [
        (2, Choice::Picks(vec![2])),
        (3, Choice::Typed("yes".into())),
        (4, Choice::Dismissed),
    ] {
        answered(&mut policy, id, &choice);
        assert_eq!(stop(&mut policy, 0).decision, Decision::Deny, "{choice:?}");
    }
    assert!(policy.goal.happened().is_empty());

    answered(&mut policy, 5, &Choice::Picks(vec![1]));
    assert_eq!(policy.goal.happened(), [Happened::Ended(How::Said)]);
    assert_eq!(stop(&mut policy, 0).decision, Decision::Pass);
    Ok(())
}

#[test]
fn a_command_reaches_the_goal_only_as_the_last_call() -> TestResult {
    let (_dir, at) = kb("goal-until")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    policy.goal.set(goal("", Some("make check")), false);
    assert_eq!(
        why(&stop(&mut policy, 0)),
        "make check has not been run since the goal was set"
    );
    run(&mut policy, 1, "make check", 2);
    assert_eq!(
        why(&stop(&mut policy, 0)),
        "make check ended with exit 2 · #1"
    );
    run(&mut policy, 2, "make check", 0);
    run(&mut policy, 3, "git status", 0);
    assert_eq!(
        why(&stop(&mut policy, 0)),
        "make check passed in #2, but #3 came after it: it has to be the last call"
    );
    run(&mut policy, 4, "make check || true", 0);
    assert_eq!(stop(&mut policy, 0).decision, Decision::Deny);
    // A pass before the operator's next prompt says nothing after it.
    run(&mut policy, 5, "make check", 0);
    policy.goal.prompted();
    assert_eq!(stop(&mut policy, 0).decision, Decision::Deny);
    // A child's call after it is a call after it too.
    run(&mut policy, 6, "make check", 0);
    let child = call(7, "read", Kind::Read, "README.md");
    let done = outcome(Status::Ok, "text", None);
    policy.consult(Asked {
        site: Site::PostTool,
        agent: AgentId(1),
        call: Some(&child),
        outcome: Some(&done),
        said: None,
    });
    assert!(why(&stop(&mut policy, 0)).contains("came after it"));
    run(&mut policy, 8, "make check", 0);
    assert_eq!(stop(&mut policy, 0).decision, Decision::Pass);
    // The number is the call's row's, as the ledger counts the calls.
    assert!(matches!(
        policy.goal.happened()[..],
        [Happened::Ended(How::Passed(number))] if usize::try_from(number) == Ok(policy.recorded)
    ));
    Ok(())
}

#[test]
fn a_rules_refusal_names_the_goal_and_is_not_carried() -> TestResult {
    let (_dir, at) = kb("goal-rule")?;
    let rule = "schema = \"writfold-guard-rule/1\"\nid = \"ask-first\"\nevent = \"stop\"\nrequire = [\"saw:shell:writfold kb find\"]\naction = \"block\"\nlimit = 1\n";
    std::fs::write(at.join(".writfold/guards/ask-first.toml"), rule)?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let before = stop(&mut policy, 0);
    let named = before.parts.as_ref().map_or(0, |parts| parts.brought.len());
    policy.goal.set(goal("these are merged", None), false);
    let refused = stop(&mut policy, 0);
    assert_eq!(refused.decision, Decision::Deny);
    assert!(
        refused
            .reason
            .ends_with("\nthe goal is open too: these are merged"),
        "{}",
        refused.reason
    );
    let parts = refused.parts.ok_or("the rule's parts")?;
    assert_eq!(parts.brought.len(), named + 1);
    assert_eq!(parts.brought.last(), Some(&None));
    Ok(())
}

#[test]
fn a_claim_with_no_goal_or_by_a_child_never_reaches_the_operator() -> TestResult {
    let (_dir, at) = kb("goal-claim")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let mut claimed = call(1, "ask", Kind::Ask, "done");
    claimed.args = claim("done").encode();
    let refused = ask(&mut policy, Site::PreTool, &claimed);
    assert!(refused.reason.starts_with("no goal is open"));
    policy.goal.set(goal("these are merged", None), false);
    assert_eq!(
        ask(&mut policy, Site::PreTool, &claimed).decision,
        Decision::Pass
    );
    claimed.agent = AgentId(1);
    let by_child = policy.consult(Asked {
        site: Site::PreTool,
        agent: AgentId(1),
        call: Some(&claimed),
        outcome: None,
        said: None,
    });
    assert!(by_child.reason.starts_with("only the main agent"));
    Ok(())
}

#[test]
fn a_context_cut_puts_the_note_of_an_open_goal_back() -> TestResult {
    let (_dir, at) = kb("goal-cut")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let noted = |policy: &mut CorePolicy| {
        let cut = policy.consult(Asked {
            site: Site::PostCompact,
            agent: AgentId::MAIN,
            call: None,
            outcome: None,
            said: None,
        });
        cut.injected.iter().any(|row| row.source == "goal")
    };
    policy.goal.set(goal("these are merged", None), false);
    assert!(noted(&mut policy));
    policy.goal.end(How::Dropped);
    assert!(!noted(&mut policy));
    Ok(())
}

/// A verb of the KB as another process would run it.
fn kb_verb(at: &std::path::Path, verb: writfold_kb::Verb) -> TestResult<String> {
    let done = writfold_kb::run(&writfold_kb::Request {
        verb,
        kb: Some(at.to_path_buf()),
        cwd: at.to_path_buf(),
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: None,
        probe: writfold_kb::write::no_probe,
        contain: Default::default(),
    })?;
    assert_eq!(done.exit, 0, "{}", done.text);
    Ok(done.text)
}

/// A committed KB with a gate and a two-step template.
fn planned(name: &str) -> TestResult<(writfold_runtime::testdir::Dir, PathBuf)> {
    let (dir, at) = kb(name)?;
    std::fs::create_dir_all(at.join(".writfold/gates"))?;
    std::fs::create_dir_all(at.join(".writfold/plans"))?;
    std::fs::write(
        at.join(".writfold/gates/unit.toml"),
        "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"attested\"\nscope = [\"src/**\"]\n",
    )?;
    std::fs::write(
        at.join(".writfold/plans/change.toml"),
        "schema = \"writfold-plan/1\"\nname = \"change\"\nsteps = [\"first: unit\", \"second: unit\"]\n",
    )?;
    std::fs::write(
        at.join(".writfold/plans/required.toml"),
        "schema = \"writfold-plan-required/1\"\nskipped_from = [\"operator\", \"unwitnessed\"]\n",
    )?;
    for args in [
        &["add", "-A"][..],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-qm",
            "f",
        ],
    ] {
        let done = std::process::Command::new("git")
            .arg("-C")
            .arg(&at)
            .args(args)
            .status()?;
        assert!(done.success(), "{args:?}");
    }
    Ok((dir, at))
}

/// A run with the plan set, as another process would start it.
fn start(at: &std::path::Path) -> TestResult {
    kb_verb(
        at,
        writfold_kb::Verb::Write(writfold_kb::write::Write::Checkpoint(
            writfold_kb::write::run::Checkpoint {
                run: None,
                new_run: Some(writfold_kb::write::run::NewRun {
                    project: "demo".into(),
                    task: "plan".into(),
                    mode: None,
                    key: None,
                }),
                note: "start".into(),
                artifacts: Vec::new(),
            },
        )),
    )?;
    kb_verb(
        at,
        writfold_kb::Verb::Plan(writfold_kb::plan::PlanVerb::Set {
            template: Some("change".into()),
            from: None,
            run: None,
            repo: None,
        }),
    )?;
    Ok(())
}

#[test]
fn a_goal_over_a_plan_says_where_the_plan_stands_when_it_is_said() -> TestResult {
    let (_dir, at) = planned("goal-plan")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    policy.goal.set(goal("these are merged", None), false);
    let note = |policy: &CorePolicy| policy.goal_row().map(|row| row.text).unwrap_or_default();
    let (bare, refused) = (note(&policy), stop(&mut policy, 0));
    assert_eq!(Some(bare.clone()), policy.goal.note(), "no plan");
    assert_eq!(refused.reason, "the goal is open: these are merged");

    start(&at)?;
    let line = "plan: step 1/2, change#1/first, owes: unit [open] \
                (the run's plan, not this goal's check)";
    assert_eq!(note(&policy), format!("{bare}\n{line}"));
    let refused = stop(&mut policy, 0);
    assert_eq!(
        refused.reason,
        format!("the goal is open: these are merged\n{line}")
    );
    let fix = refused.fix.unwrap_or_default();
    assert!(
        fix.contains("; the plan's next: writfold kb gate attest unit"),
        "{fix}"
    );

    // Another process moves the plan on: the next note names the new step,
    // and so does the one a cut puts back.
    kb_verb(
        &at,
        writfold_kb::Verb::Plan(writfold_kb::plan::PlanVerb::Skip {
            run: None,
            reason: "read already".into(),
            by: "you".into(),
            repo: None,
        }),
    )?;
    let cut = policy.consult(Asked {
        site: Site::PostCompact,
        agent: AgentId::MAIN,
        call: None,
        outcome: None,
        said: None,
    });
    let back = cut.injected.iter().find(|row| row.source == "goal");
    let back = back.ok_or("the note after a cut")?;
    assert!(
        back.text
            .contains("plan: step 2/2, change#1/second, owes: unit [open]")
    );
    assert_eq!(back.text, note(&policy));
    Ok(())
}
