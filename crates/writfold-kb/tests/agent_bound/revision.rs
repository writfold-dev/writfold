//! A revision can change which step owes the same mode, not which step a
//! worker reported on.
use super::{MODE, PLAN, REPORT, invocations, outcome_of, prepare, put, report, set, setup};
use crate::helpers::{self, RUN};
use crate::support::{NOW, TestResult, World};
use writfold_kb::Verb;
use writfold_kb::deliver::DeliverVerb;
use writfold_kb::plan::PlanVerb;

fn reviews(gates: &str) -> TestResult<World> {
    let w = setup()?;
    put(&w, ".writfold/deliveries/review.toml", MODE)?;
    let plan = PLAN
        .replace("prep:", "prep: deliver:review")
        .replace("deliver:review", gates);
    put(&w, ".writfold/plans/claims-review.toml", &plan)?;
    let (text, exit) = set(&w, "claims-review")?;
    assert_eq!(exit, 0, "{text}");
    Ok(w)
}

fn revise(w: &World, steps: [&str; 2]) -> TestResult {
    let mut request = w.request(Verb::Plan(PlanVerb::Status {
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        gates: false,
    }));
    request.json = true;
    let (text, exit) = w.run(&request)?;
    assert_eq!(exit, 0, "{text}");
    let status: serde_json::Value = serde_json::from_str(&text)?;
    let verb = Verb::Plan(PlanVerb::Revise {
        run: RUN.into(),
        parent: status["trailer"]["parent"].as_str().ok_or("parent")?.into(),
        steps: steps
            .iter()
            .map(|s| format!("claims-review#1/{s}"))
            .collect(),
        reason: "swap reviews".into(),
        by: "owner".into(),
        repo: Some(w.code.clone()),
    });
    let (text, exit) = helpers::call(w, verb)?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}

fn checked_report(w: &World, at: i64) -> TestResult<String> {
    let before = invocations(w);
    let (text, exit) = prepare(w, &format!("pkg-{at}"))?;
    assert_eq!(exit, 0, "{text}");
    let name = invocations(w)
        .into_iter()
        .find(|n| !before.contains(n))
        .ok_or("no new invocation")?;
    let c = report(w, Some(name.trim_end_matches(".json")), REPORT, at)?;
    let got = outcome_of(w, &c, at + 10)?;
    assert!(got.starts_with("(pass)"), "{got}");
    Ok(c)
}

#[test]
fn a_report_does_not_advance_a_different_step_after_revision() -> TestResult {
    let w = reviews("deliver:review")?;
    let c = checked_report(&w, NOW + 10)?;
    revise(&w, ["review", "prep"])?;
    let events = helpers::events(&w);
    let (status, _) = helpers::status(&w, true)?;
    assert!(
        status.contains("claims-review#1/review [current]"),
        "{status}"
    );
    let (text, exit) = helpers::advance(&w)?;
    assert_eq!(exit, 3, "{status}\n{text}");
    assert_eq!(helpers::events(&w), events);
    assert!(status.contains("owes: deliver:review [open]"), "{status}");
    let (text, _) = helpers::deliver_status(&w)?;
    assert!(text.contains("invocation.bound [satisfied]"), "{text}");
    assert!(!text.contains("step: decides"), "{text}");
    assert!(outcome_of(&w, &c, NOW + 30)?.starts_with("(pass)"));
    revise(&w, ["prep", "review"])?;
    let (text, exit) = helpers::advance(&w)?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}

#[test]
fn neither_a_foreign_post_nor_an_older_success_meets_the_step() -> TestResult {
    let w = reviews("deliver:review posted:review")?;
    for (at, next) in [
        (NOW + 10, ["review", "prep"]),
        (NOW + 40, ["prep", "review"]),
    ] {
        let id = checked_report(&w, at)?;
        let post = DeliverVerb::Posted {
            candidate: Some(id),
            reference: format!("https://example.org/reviews/{at}"),
            by: "owner".into(),
            run: Some(RUN.into()),
            mode: None,
        };
        let (text, exit) = helpers::deliver(&w, post, at + 20)?;
        assert_eq!(exit, 0, "{text}");
        let (text, _) = helpers::status(&w, true)?;
        assert!(text.contains("gate: posted:review [attested]"), "{text}");
        revise(&w, next)?;
    }
    let (text, _) = helpers::status(&w, true)?;
    assert!(text.contains("gate: deliver:review [open]"), "{text}");
    assert!(text.contains("gate: posted:review [open]"), "{text}");
    assert!(!text.contains("posted: by"), "{text}");
    let (text, exit) = helpers::advance(&w)?;
    assert_eq!(exit, 3, "{text}");
    Ok(())
}

#[test]
fn a_report_needs_its_invocation_step_and_its_recorded_candidate_step() -> TestResult {
    let w = reviews("deliver:review")?;
    let id = checked_report(&w, NOW + 10)?;
    let path =
        w.kb.join(format!("runs/{RUN}/deliveries/{id}/delivery.json"));
    let mut m: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
    // A manifest naming another step does not bind; one with no step is
    // unread (#496).
    assert_eq!(m["step"], "claims-review#1/prep");
    m["step"] = serde_json::json!("claims-review#1/review");
    std::fs::write(&path, serde_json::to_vec(&m)?)?;
    let (text, _) = helpers::status(&w, true)?;
    assert!(text.contains("gate: deliver:review [open]"), "{text}");
    m.as_object_mut().ok_or("manifest")?.remove("step");
    std::fs::write(path, serde_json::to_vec(&m)?)?;
    let (text, _) = helpers::status(&w, true)?;
    assert!(!text.contains("gate: deliver:review [satisfied]"), "{text}");
    revise(&w, ["review", "prep"])?;
    let (text, exit) = helpers::advance(&w)?;
    assert_eq!(exit, 3, "{text}");
    Ok(())
}

#[test]
fn a_candidate_without_an_invocation_can_follow_the_mode() -> TestResult {
    let w = reviews("deliver:pr-comment")?;
    let id = helpers::prepare(&w, "pr-comment", helpers::CLEAN, NOW + 10)?;
    helpers::check(&w, &id, NOW + 20)?;
    revise(&w, ["review", "prep"])?;
    let (text, exit) = helpers::advance(&w)?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("claims-review#1/review [done]"), "{text}");
    Ok(())
}
