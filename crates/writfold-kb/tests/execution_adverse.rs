//! The execution view's adverse cases (#332, first slice): a missing and
//! a duplicate definition, unread and missing roots, a stale receipt, a
//! candidate naming an invocation the run does not hold, and a definition
//! edited after prepare. A reference that does not resolve stays an edge
//! and is left over; "none" is said only over a whole scope (law U); a
//! standing is the verbs' own, never promoted (law P).
mod agent_support;
mod execution_support;
#[path = "plan_deliver/helpers.rs"]
mod helpers;
mod support;

use agent_support::TOOL;
use execution_support::{
    edge, example, gate_status, inspect, judged, plan_status, prepare, report, run_gate, view,
    view_of,
};
use helpers::RUN;
use support::TestResult;
use writfold_core::guard::Fact;
use writfold_kb::execution::{Target, View, json};

const STEP: &str = "claims-review#1/review";

fn grants(v: &View, tool: &str) -> Fact {
    let to = format!(":{tool}");
    v.any("definitions", |e| e.rel == "grants" && e.to.ends_with(&to))
}

fn left_over(v: &View, what: &str) -> bool {
    let remainder = json::to_json(v)["remainder"].clone();
    (remainder.as_array().into_iter().flatten())
        .any(|r| r["what"].as_str().is_some_and(|w| w.contains(what)))
}

#[test]
fn a_whole_scope_says_none_and_a_witness_says_yes() -> TestResult {
    let v = view(&example()?)?;
    assert_eq!(grants(&v, "repo.read"), Fact::Met);
    assert_eq!(grants(&v, "no.such.tool"), Fact::Unmet);
    Ok(())
}

#[test]
fn a_missing_tool_is_an_unresolved_edge_never_deleted() -> TestResult {
    let w = example()?;
    std::fs::remove_file(w.kb.join(".writfold/tools/git.diff.toml"))?;
    let v = view(&w)?;
    let e = edge(&v, "agent:kb:reviewer", "grants", "tool:*:git.diff").ok_or("deleted")?;
    assert_eq!(e.target, Target::Unresolved);
    assert!(left_over(&v, "tool:*:git.diff") && !v.whole("definitions"));
    // Partial now: neither the missing tool nor any other is said absent.
    assert_eq!(grants(&v, "git.diff"), Fact::Unknown);
    assert_eq!(grants(&v, "no.such.tool"), Fact::Unknown);
    let shown = inspect(&w)?;
    assert_eq!(shown["trailer"]["answer"], "refused");
    let node = v.node("agent:kb:reviewer").ok_or("no profile")?;
    let refused = shown["trailer"]["refused"].as_str().unwrap_or_default();
    assert!(
        node.judgment
            .iter()
            .any(|(k, r)| k == "refused" && r == refused)
    );
    Ok(())
}

#[test]
fn a_tool_in_both_roots_is_ambiguous_and_never_a_witness() -> TestResult {
    let w = example()?;
    let path = w.code.join(".writfold/tools");
    std::fs::create_dir_all(&path)?;
    std::fs::write(path.join("repo.read.toml"), TOOL)?;
    let v = view(&w)?;
    let e = edge(&v, "agent:kb:reviewer", "grants", "tool:*:repo.read").ok_or("deleted")?;
    assert_eq!(e.target, Target::Ambiguous);
    assert!(
        v.node("tool:kb:repo.read").is_some() && v.node("tool:demo-service:repo.read").is_some()
    );
    assert_eq!(grants(&v, "repo.read"), Fact::Unknown);
    assert_eq!(inspect(&w)?["trailer"]["answer"], "refused");
    Ok(())
}

#[test]
fn an_unread_root_never_says_none() -> TestResult {
    let w = example()?;
    let v = view_of(
        &w,
        Some(RUN),
        Some(std::path::Path::new("no-such-repository")),
    )?;
    assert!(left_over(&v, "no-such-repository") && !v.whole("definitions"));
    assert_eq!(grants(&v, "no.such.tool"), Fact::Unknown);
    let v = view_of(
        &w,
        Some("run-20990101T000000Z-000000"),
        Some(w.code.as_path()),
    )?;
    assert!(v.run.is_none() && !v.whole("run"));
    assert_eq!(v.any("run", |e| e.rel == "stands-on"), Fact::Unknown);
    // The definitions are still read whole without the run.
    assert_eq!(grants(&v, "no.such.tool"), Fact::Unmet);
    Ok(())
}

#[test]
fn a_stale_receipt_never_stands_as_satisfied() -> TestResult {
    let w = example()?;
    run_gate(&w)?;
    assert_eq!(judged(&view(&w)?, STEP, "unit"), Some("satisfied"));
    std::fs::write(w.code.join("src/ledger.rs"), "pub fn changed() {}\n")?;
    let v = view(&w)?;
    let gate = gate_status(&w)?["rows"][0]["status"].clone();
    assert_eq!(judged(&v, STEP, "unit"), gate.as_str());
    assert_ne!(judged(&v, STEP, "unit"), Some("satisfied"), "{gate}");
    let plan = plan_status(&w)?.to_string();
    let shown = format!("unit [{}]", judged(&v, STEP, "unit").unwrap_or_default());
    assert!(plan.contains(&shown), "{plan}");
    let stands = (v.edges.iter()).filter(|e| e.rel == "stands-on" && e.to.contains("/gates/unit-"));
    assert!(
        stands
            .into_iter()
            .all(|e| e.standing.as_deref() != Some("satisfied"))
    );
    Ok(())
}

#[test]
fn a_candidate_naming_another_invocation_is_unresolved() -> TestResult {
    let w = example()?;
    let id = prepare(&w)?;
    let c = report(&w, &id)?;
    let manifest =
        w.kb.join(format!("runs/{RUN}/deliveries/{c}/delivery.json"));
    let text = std::fs::read_to_string(&manifest)?;
    std::fs::write(&manifest, text.replace(&id, "20990101T000000Z-000000"))?;
    let v = view(&w)?;
    let e = edge(&v, &c, "reports", "20990101T000000Z-000000.json").ok_or("deleted")?;
    assert_eq!(e.target, Target::Unresolved);
    assert!(!v.whole("run"));
    // Its own invocation is not reported by it.
    let own = format!("{id}.json");
    assert!(edge(&v, &c, "reports", &own).is_none());
    Ok(())
}

#[test]
fn a_definition_edited_after_prepare_keeps_the_recorded_revision() -> TestResult {
    let w = example()?;
    prepare(&w)?;
    let skill = w.kb.join(".writfold/skills/verify-claims.toml");
    let text = std::fs::read_to_string(&skill)?;
    std::fs::write(
        &skill,
        text.replace("quote the lines that do", "quote them"),
    )?;
    let v = view(&w)?;
    let used = edge(&v, ".json", "used", "skill:kb:verify-claims").ok_or("no used edge")?;
    let now = v.node("skill:kb:verify-claims").ok_or("no skill")?;
    assert!(used.revision.is_some() && now.revision.is_some());
    assert_ne!(used.revision, now.revision);
    Ok(())
}
