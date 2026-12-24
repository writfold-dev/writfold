//! Withdrawal must still have a resolved route and an unbound candidate
//! when the write lock is acquired, not just when it picks the candidate.
#[path = "../plan_deliver/helpers.rs"]
mod delivery;

use super::super::{Files, ORIGINAL, REVISED, RUN, check, parent, planned_with, revise};
use super::{capture, stale};
use crate::support::{NOW, TestResult, World};
use writfold_kb::Verb;
use writfold_kb::deliver::DeliverVerb;
use writfold_kb::plan::PlanVerb;

fn ready() -> TestResult<(World, Verb)> {
    let w = planned_with(delivery::fixture()?, " deliver:pr-comment")?;
    let id = delivery::prepare(&w, "pr-comment", delivery::CLEAN, NOW + 60)?;
    let (text, exit) = delivery::check(&w, &id, NOW + 120)?;
    assert_eq!(exit, 0, "{text}");
    let withdraw = Verb::Deliver(DeliverVerb::Withdraw {
        candidate: Some(id),
        reason: "not meant".into(),
        by: "author".into(),
        run: Some(RUN.into()),
        mode: None,
    });
    Ok((w, withdraw))
}

#[test]
fn unresolved_revision_blocks_withdrawal() -> TestResult {
    let (w, withdraw) = ready()?;
    let name = format!("revise-{}.json", "a".repeat(64));
    let path = w.kb.join(format!("runs/{RUN}/plan/{name}"));
    stale(&w, withdraw, &Files::from([(path, b"{}".to_vec())]))
}

#[test]
fn concurrent_advance_binds_the_candidate_before_withdrawal() -> TestResult {
    let (w, withdraw) = ready()?;
    let advance = Verb::Plan(PlanVerb::Advance {
        about: Vec::new(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    });
    let winner = capture(&w, advance)?;
    stale(&w, withdraw, &winner)?;
    let (text, _) = delivery::deliver_status(&w)?;
    assert!(text.contains("bound to change#1/work [done]"), "{text}");
    Ok(())
}

#[test]
fn same_current_revision_blocks_only_the_stale_withdrawal() -> TestResult {
    let (w, withdraw) = ready()?;
    let old = parent(&w, ORIGINAL)?;
    let winner = capture(&w, revise(&old, REVISED))?;
    stale(&w, withdraw.clone(), &winner)?;
    parent(&w, REVISED)?;
    check(&w.request(withdraw), 0)
}
