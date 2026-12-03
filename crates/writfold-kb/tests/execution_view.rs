//! The execution view's normal form (#332, first slice) on the agent
//! example walked by the fake worker: every edge has a source, the trace
//! runs from profile to reflection, and what it copies agrees with
//! `agent inspect`, `plan status --gates` and `gate status` on the same
//! snapshot, before and after the index is rebuilt.
mod agent_support;
mod execution_support;
#[path = "plan_deliver/helpers.rs"]
mod helpers;
mod support;

use execution_support::{
    edge, example, gate_status, inspect, judged, plan_status, prepare, report, run_gate, view,
    walked,
};
use helpers::RUN;
use serde_json::Value;
use support::{TestResult, World};
use writfold_core::guard::Fact;
use writfold_kb::Verb;
use writfold_kb::execution::{Class, SCHEMA, Target, View, json};

const STEP: &str = "claims-review#1/review";

/// The edge, resolved, of the class given.
fn traced(v: &View, (from, rel, to): (&str, &str, &str), class: Class) {
    let e = edge(v, from, rel, to);
    assert!(
        e.is_some_and(|e| e.target == Target::Resolved && e.class == class),
        "{from} {rel} {to}: {e:?}"
    );
}

/// The trace, link by link: profile, skill, tool, template, step, gate
/// and delivery, invocation, candidate, receipt, statement, premise and
/// reflection, each with the class of its source.
fn trace(step: &str, run: &str) -> Vec<((String, &'static str, String), Class)> {
    use Class::{Attested, Checked, Declaration, Observation};
    let links = [
        (
            "agent:kb:reviewer",
            "includes",
            "skill:kb:verify-claims",
            Declaration,
        ),
        (
            "agent:kb:reviewer",
            "grants",
            "tool:kb:repo.read",
            Declaration,
        ),
        (
            "skill:kb:verify-claims",
            "requires",
            "tool:kb:git.diff",
            Declaration,
        ),
        (
            "skill:kb:verify-claims",
            "names-plan",
            "template:kb:claims-review",
            Declaration,
        ),
        (
            "template:kb:claims-review",
            "has-step",
            "claims-review/review",
            Declaration,
        ),
        (
            "claims-review/review",
            "owes",
            "delivery-mode:kb:claims-report",
            Declaration,
        ),
        (
            step,
            "instance-of",
            "template-step:kb:claims-review/review",
            Observation,
        ),
        (step, "owes", "gate:kb:unit", Declaration),
        (".json", "prepared-for", "agent:kb:reviewer", Observation),
        (".json", "at-step", step, Observation),
        (".json", "used", "skill:kb:verify-claims", Observation),
        ("", "reports", ".json", Observation),
        (".json", "checks", "", Checked),
        (".json", "states", "", Attested),
        (step, "stands-on", "", Attested),
        (step, "premise", "record:HBR-101", Observation),
        (run, "reflection", "checkpoint.md", Observation),
    ];
    (links.into_iter())
        .map(|(f, r, t, c)| ((f.to_owned(), r, t.to_owned()), c))
        .collect()
}

#[test]
fn the_view_traces_the_worker_from_profile_to_reflection() -> TestResult {
    let v = view(&walked()?)?;
    let step = format!("step:{RUN}:{STEP}");
    for ((from, rel, to), class) in trace(&step, &format!("run:{RUN}")) {
        traced(&v, (&from, rel, &to), class);
    }
    // A template step and the step instantiated from it never collide.
    let (template, instance) = ("template-step:kb:claims-review/review", step.as_str());
    assert!(v.node(template).is_some() && v.node(instance).is_some());
    for e in &v.edges {
        assert!(!e.source.is_empty(), "{e:?}");
        if e.target == Target::Resolved {
            assert!(
                v.node(&e.to).is_some(),
                "a resolved edge names a node: {e:?}"
            );
        }
    }
    assert!(v.whole("definitions") && v.whole("run"), "{:?}", v.left);
    assert!(!v.whole("calls"));
    assert_eq!(json::to_json(&v)["schema"], SCHEMA);
    Ok(())
}

/// Each reference `agent inspect` lists is an edge of the view from the
/// same file and key, resolved exactly when inspect found it, and the
/// profile's closure is the digest inspect prints.
fn agrees_with_inspect(w: &World, v: &View) -> TestResult {
    let shown = inspect(w)?;
    let rows = shown["rows"].as_array().cloned().unwrap_or_default();
    for row in rows.iter().filter(|r| r["kind"] != "agent") {
        let at = row["at"].as_str().unwrap_or_default();
        let (word, rest) = at.split_once(" via `").ok_or(at.to_owned())?;
        let (key, file) = rest.split_once("` in ").ok_or(at.to_owned())?;
        let id = format!(":{}", row["id"].as_str().unwrap_or_default());
        let source = format!("{file}#{key}");
        let e = (v.edges.iter()).find(|e| e.source == source && e.to.ends_with(&id));
        let e = e.ok_or(format!("no edge for {row}"))?;
        assert_eq!(e.target == Target::Resolved, word == "found", "{row} {e:?}");
    }
    let node = v.node("agent:kb:reviewer").ok_or("no profile node")?;
    let answer = &shown["trailer"]["answer"];
    assert!(
        node.judgment
            .iter()
            .any(|(k, a)| k == "answer" && answer == a.as_str())
    );
    let digest = shown["trailer"]["digest"].as_str();
    if let Some(digest) = digest {
        assert!(
            node.judgment
                .iter()
                .any(|(k, d)| k == "digest" && d == digest)
        );
    }
    Ok(())
}

#[test]
fn it_agrees_with_agent_inspect() -> TestResult {
    let w = walked()?;
    agrees_with_inspect(&w, &view(&w)?)
}

/// Each gate of each step `plan status --gates` lists stands in the view
/// as it lists it, and each gate `gate status` lists stands so at the
/// step that owes it.
fn agrees_with_status(w: &World, v: &View) -> TestResult {
    let plan = plan_status(w)?;
    let rows = plan["rows"].as_array().cloned().unwrap_or_default();
    let mut seen = 0;
    for row in rows.iter().filter(|r| r["kind"] == "step") {
        let step = row["id"].as_str().unwrap_or_default();
        let more = row["more"].as_array().cloned().unwrap_or_default();
        for gate in more.iter().filter(|m| m["label"] == "gate") {
            let id = gate["text"].as_str().unwrap_or_default();
            let id = id.split(' ').next().unwrap_or_default();
            assert_eq!(judged(v, step, id), gate["status"].as_str(), "{gate}");
            seen += 1;
        }
    }
    let gates = gate_status(w)?;
    for row in (gates["rows"].as_array().into_iter().flatten()).filter(|r| r["kind"] == "gate") {
        let id = row["id"].as_str().unwrap_or_default();
        assert_eq!(judged(v, STEP, id), row["status"].as_str(), "{row}");
        seen += 1;
    }
    assert!(seen >= 3, "{plan} {gates}");
    Ok(())
}

#[test]
fn its_standings_are_plan_status_and_gate_status() -> TestResult {
    let w = example()?;
    let id = prepare(&w)?;
    // Before anything is delivered or run: open, as the verbs say.
    agrees_with_status(&w, &view(&w)?)?;
    assert_eq!(judged(&view(&w)?, STEP, "unit"), Some("open"));
    report(&w, &id)?;
    run_gate(&w)?;
    agrees_with_status(&w, &view(&w)?)?;
    let (text, exit) = helpers::advance(&w)?;
    assert_eq!(exit, 0, "{text}");
    let v = view(&w)?;
    agrees_with_status(&w, &v)?;
    assert_eq!(judged(&v, STEP, "unit"), Some("satisfied"));
    let stands = (v.edges.iter()).filter(|e| e.rel == "stands-on");
    let standings: Vec<&str> = stands.filter_map(|e| e.standing.as_deref()).collect();
    assert_eq!(standings.len(), 2, "{standings:?}");
    Ok(())
}

/// A shown standing stands on its source's class; a declaration and an
/// observation carry none; a grant is never an observed call.
#[test]
fn a_class_is_never_promoted() -> TestResult {
    let v = view(&walked()?)?;
    for e in &v.edges {
        match (e.class, e.standing.as_deref()) {
            (Class::Declaration | Class::Observation, s) => assert_eq!(s, None, "{e:?}"),
            (Class::Attested, Some(s)) => assert_eq!(s, "attested", "{e:?}"),
            (Class::Waived, Some(s)) => assert_eq!(s, "waived", "{e:?}"),
            (Class::Checked, Some(s)) => assert!(
                ["satisfied", "open", "stale", "failed", "unknown"].contains(&s),
                "{e:?}"
            ),
            (_, None) => {}
        }
    }
    assert!(edge(&v, "agent:kb:reviewer", "grants", "tool:kb:repo.read").is_some());
    assert!(v.edges.iter().all(|e| e.rel != "called"));
    assert_eq!(v.any("calls", |e| e.rel == "called"), Fact::Unknown);
    Ok(())
}

fn normal(w: &World) -> TestResult<Value> {
    Ok(json::to_json(&view(w)?))
}

#[test]
fn the_view_is_the_same_after_the_index_is_rebuilt() -> TestResult {
    let w = walked()?;
    let before = normal(&w)?;
    assert_eq!(normal(&w)?, before, "two reads of one snapshot differ");
    let (text, exit) = helpers::call(&w, Verb::IndexRebuild)?;
    assert_eq!(exit, 0, "{text}");
    assert_eq!(normal(&w)?, before);
    agrees_with_inspect(&w, &view(&w)?)?;
    agrees_with_status(&w, &view(&w)?)
}
