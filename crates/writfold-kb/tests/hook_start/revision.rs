//! Revision history competes with the summary for a bounded page.
use super::{
    HookOutput, PlanVerb, RUN, TestResult, Verb, hook, indexed, json, planned, planned_with, put,
    start, state, world,
};

#[test]
fn compaction_without_a_plan_is_silent() -> TestResult {
    let w = world(&[])?;
    indexed(&w)?;
    let input = json!({"session_id": "s-1", "source": "compact", "cwd": w.kb});
    let quiet = |out: HookOutput, why: &str| {
        assert_eq!(out.stdout, "", "{why}");
        assert!(out.stderr.starts_with("writfold kb hook: "), "{why}");
    };
    quiet(hook(&w, "session-start", &input), "no current run");
    writfold_kb::runs::set_current(&state(&w), RUN)?;
    quiet(hook(&w, "session-start", &input), "a run with no plan");
    writfold_kb::runs::set_current(&state(&w), "run-gone")?;
    quiet(hook(&w, "session-start", &input), "a run the KB lacks");
    Ok(())
}

#[test]
fn compaction_keeps_the_summary_when_revision_history_fills_the_page() -> TestResult {
    let w = planned_with(
        "schema = \"writfold-plan/1\"\nname = \"change\"\nsteps = [\"build:\", \"test:\"]\n",
    )?;
    let mut status = w.request(Verb::Plan(PlanVerb::Status {
        run: Some(RUN.into()),
        repo: None,
        gates: false,
    }));
    status.cwd = w.code.clone();
    status.budget = writfold_kb::hook::PLAN_BUDGET;
    let (before, _) = w.run(&status)?;
    let parent = before
        .split_whitespace()
        .find_map(|word| word.strip_prefix("parent="))
        .ok_or("no revision parent")?;
    let revise = PlanVerb::Revise {
        run: RUN.into(),
        parent: parent.into(),
        steps: vec!["change#1/test".into(), "change#1/build".into()],
        reason: "é".repeat(1500),
        by: "reviewer".into(),
        repo: Some(w.code.clone()),
    };
    let advance = PlanVerb::Advance {
        about: Vec::new(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    };
    for verb in [revise, advance.clone(), advance] {
        let (text, exit) = w.run(&w.request(Verb::Plan(verb)))?;
        assert_eq!(exit, 0, "{text}");
    }
    let plans = w.kb.join(".writfold/plans");
    put(
        &plans.join("publish.toml"),
        "schema = \"writfold-plan/1\"\nname = \"publish\"\nsteps = [\"ship:\"]\n",
    )?;
    put(
        &plans.join("required.toml"),
        "schema = \"writfold-plan-required/1\"\nend = [\"publish\"]\n",
    )?;
    let (page, _) = w.run(&status)?;
    assert_eq!(page.matches(" [done] ").count(), 2, "{page}");
    assert!(page.contains("shown=2 omitted=2"), "{page}");
    assert!(page.contains("summary=incomplete"), "{page}");
    for source in ["compact", "startup"] {
        let context = start(&w, source)?;
        assert!(
            context.contains(&format!("for run {RUN}: plan incomplete")),
            "{context}"
        );
    }
    Ok(())
}

#[test]
fn compaction_is_silent_on_an_unreadable_revision() -> TestResult {
    let w = planned()?;
    let file = format!("runs/{RUN}/plan/revise-{}.json", "a".repeat(64));
    put(&w.kb.join(file), "{}")?;
    assert!(start(&w, "compact")?.is_empty());
    Ok(())
}
