use super::*;
use writfold_core::gate::{Standing, State};
use writfold_core::guard::Fact;
use writfold_core::native::goal::plan::{
    self as gp, GoalPlan, GoalPlanOffer, GoalPlanStep, GoalPlanVerdict,
};
use writfold_core::policy::{Close, Facts, Pin};

fn sample_plan(steps: Vec<GoalPlanStep>, facts: Facts) -> FoldedPlan {
    let step_names = steps
        .iter()
        .map(|s| (s.id, format!("step-{}", s.id)))
        .collect();
    FoldedPlan {
        run_id: "run-1".to_owned(),
        template: "change".to_owned(),
        digest: 42,
        plan: GoalPlan {
            read: true,
            run: id_hash("run-1"),
            steps,
            facts,
        },
        step_names,
        bare_open: Vec::new(),
        bare_done: Vec::new(),
        exceptions: Vec::new(),
        done_count: 0,
        open_count: 0,
        templates: vec!["change".to_owned()],
        step_tools: Vec::new(),
    }
}

fn clean_facts() -> Facts {
    Facts {
        run_closed: false,
        required_present: true,
        pin: Pin::Same,
        repinned: false,
        stale: false,
    }
}

#[test]
fn gate_targets_require_fresh_passing_receipt_after_approval() {
    let approved_at = time::parse("2026-12-10T00:00:00Z").unwrap_or(0);

    // Pre-approval passing receipt is NOT fresh.
    let rep_pre = judge_targets(
        "run-1",
        &[(
            "quality",
            Standing::Checked(State::Satisfied),
            Some(("receipts/q.json", "2026-12-01T00:00:00Z")),
        )],
        None,
        approved_at,
    );
    assert_eq!(rep_pre.fact, Fact::Met);
    assert!(!rep_pre.fresh, "pre-approval receipt must not be fresh");

    // Post-approval passing receipt IS fresh and Met.
    let rep_post = judge_targets(
        "run-1",
        &[(
            "quality",
            Standing::Checked(State::Satisfied),
            Some(("receipts/q.json", "2026-12-20T00:00:00Z")),
        )],
        None,
        approved_at,
    );
    assert_eq!(rep_post.fact, Fact::Met);
    assert!(rep_post.fresh, "post-approval receipt must be fresh");

    // Attested and waived never meet a gate goal.
    let rep_att = judge_targets(
        "run-1",
        &[("quality", Standing::Attested, None)],
        None,
        approved_at,
    );
    assert_eq!(rep_att.fact, Fact::Unmet);
    assert!(!rep_att.fresh);
}

#[test]
fn folded_plan_wires_all_plan_kernels() {
    let s1 = GoalPlanStep {
        id: 1,
        close: Close::Open,
        gated: true,
    };
    let s2 = GoalPlanStep {
        id: 2,
        close: Close::Open,
        gated: false,
    };
    assert!(gp::is_open(&s1) && !gp::is_passed(&s1));

    let open_plan = sample_plan(vec![s1, s2], clean_facts());
    assert_eq!(open_plan.offer(), GoalPlanOffer::Plan { by_host: true });
    assert_eq!(open_plan.bare_names(), vec!["step-2".to_owned()]);
    let snap = open_plan.snap();
    assert!(FoldedPlan::approve(open_plan.digest, open_plan.digest));
    assert!(!FoldedPlan::approve(open_plan.digest, open_plan.digest + 1));
    assert_eq!(open_plan.verdict(&snap), GoalPlanVerdict::Owed(1));
    assert_eq!(open_plan.fact(&snap), Fact::Unmet);
    assert!(!open_plan.reached(&snap));
    assert!(!open_plan.may_claim(Some(&snap)));
    assert!(open_plan.may_claim(None));
    let place = open_plan.told();
    assert!(place.is_some_and(|p| p.index == 1 && p.total == 2 && p.step == 1));
    assert!(
        open_plan
            .verdict_sentence(&snap)
            .contains("owes step 1 of 2")
    );

    // All steps closed with passed checks -> Complete & reached.
    let s1_done = GoalPlanStep {
        id: 1,
        close: Close::Passed,
        gated: true,
    };
    let s2_done = GoalPlanStep {
        id: 2,
        close: Close::Passed,
        gated: false,
    };
    assert!(!gp::is_open(&s1_done) && gp::is_passed(&s1_done));
    let done_plan = sample_plan(vec![s1_done, s2_done], clean_facts());
    assert_eq!(done_plan.verdict(&snap), GoalPlanVerdict::Complete);
    assert_eq!(done_plan.fact(&snap), Fact::Met);
    assert!(done_plan.reached(&snap));
    assert!(done_plan.may_claim(Some(&snap)));
    assert!(done_plan.told().is_none());

    // Skipped step -> Exceptions (never reached automatically, but may claim!).
    let s1_skip = GoalPlanStep {
        id: 1,
        close: Close::Skipped,
        gated: true,
    };
    let s2_done_exc = GoalPlanStep {
        id: 2,
        close: Close::Passed,
        gated: false,
    };
    let exc_plan = sample_plan(vec![s1_skip, s2_done_exc], clean_facts());
    assert_eq!(exc_plan.verdict(&snap), GoalPlanVerdict::Exceptions);
    assert_eq!(exc_plan.fact(&snap), Fact::Unmet);
    assert!(!exc_plan.reached(&snap));
    assert!(exc_plan.may_claim(Some(&snap)));

    // Step folding delegates open/passed classification to gp::is_open / gp::is_passed.
    let (folded, bare_open, bare_done, exceptions, done_count, open_count) = plan::fold_steps(&[
        ("design", false, &Close::Open),
        ("implement", true, &Close::Passed),
        ("review", true, &Close::Skipped),
    ]);
    assert_eq!(folded.len(), 3);
    assert_eq!(bare_open, vec!["design".to_owned()]);
    assert!(bare_done.is_empty());
    assert_eq!(exceptions, vec!["review (skipped)".to_owned()]);
    assert_eq!((done_count, open_count), (2, 1));
}
