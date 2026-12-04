//! A question of the execution view (#358, `agent view --from --rel
//! [--to]`): `out:R` over the view's edges, through `instance::interpret`.
//! An end is an edge's target; a witness is enough in any scope; "no" needs
//! the scope read whole and every edge of the relation from the node
//! resolved; `called` is never "no"; an end keeps its edge's class. And
//! the verb prints the view, its normal form and the answer as JSON.
mod agent_support;
mod execution_support;
#[path = "plan_deliver/helpers.rs"]
mod helpers;
mod support;

use agent_support::{TOOL, outcome};
use execution_support::{example, view, walked};
use helpers::RUN;
use support::{TestResult, World};
use writfold_core::guard::Fact;
use writfold_kb::Verb;
use writfold_kb::agents::AgentVerb;
use writfold_kb::execution::ask::{Question, ask};
use writfold_kb::execution::verb::{ANSWER, ViewVerb};
use writfold_kb::execution::{Class, SCHEMA, View};

const STEP: &str = "claims-review#1/review";

fn q(from: &str, rel: &str, to: Option<&str>) -> Question {
    Question {
        from: from.into(),
        rel: rel.into(),
        to: to.map(str::to_owned),
    }
}

/// The answer and the targets of its ends.
fn answer(v: &View, from: &str, rel: &str, to: Option<&str>) -> TestResult<(Fact, Vec<String>)> {
    let a = ask(v, &q(from, rel, to))?;
    Ok((a.answer(), a.ends.iter().map(|e| e.to.clone()).collect()))
}

#[test]
fn a_witness_says_yes_and_a_whole_scope_says_no() -> TestResult {
    let v = view(&example()?)?;
    let (got, ends) = answer(&v, "agent:kb:reviewer", "grants", None)?;
    assert_eq!(got, Fact::Met);
    assert_eq!(ends, ["tool:kb:git.diff", "tool:kb:repo.read"]);
    let one = answer(&v, "agent:kb:reviewer", "grants", Some("tool:kb:repo.read"))?;
    assert_eq!(one, (Fact::Met, vec!["tool:kb:repo.read".to_owned()]));
    let none = answer(&v, "agent:kb:reviewer", "grants", Some("tool:kb:no.such"))?;
    assert_eq!(none, (Fact::Unmet, Vec::new()));
    assert_eq!(
        answer(&v, "agent:kb:reviewer", "needs", None)?.0,
        Fact::Unmet
    );
    // `out:R` over the view agrees with the view's own search (law U).
    let any = v.any("definitions", |e| {
        e.from == "agent:kb:reviewer" && e.rel == "grants"
    });
    assert_eq!(any, Fact::Met);
    Ok(())
}

#[test]
fn a_grant_is_never_a_call_and_called_is_never_no() -> TestResult {
    let w = walked()?;
    let v = view(&w)?;
    let a = ask(&v, &q("agent:kb:reviewer", "grants", None))?;
    assert!(a.ends.iter().all(|e| e.class == Class::Declaration));
    let inv = (v.nodes.iter())
        .find(|n| n.kind == "invocation")
        .ok_or("no invocation")?;
    for to in [None, Some("tool:kb:repo.read")] {
        let a = ask(&v, &q(&inv.id, "called", to))?;
        assert_eq!(
            (a.scope, a.answer(), a.whole),
            ("calls", Fact::Unknown, false)
        );
        assert!(
            a.left
                .iter()
                .any(|(what, why)| what == "observed-calls" && why == "unread")
        );
    }
    // The report is an observation; what the step stands on is its own class.
    let step = format!("step:{RUN}:{STEP}");
    let stands = ask(&v, &q(&step, "stands-on", None))?;
    assert_eq!(stands.answer(), Fact::Met);
    assert!(stands.ends.iter().all(|e| e.standing.is_some()));
    assert!(stands.ends.iter().any(|e| e.class == Class::Checked));
    let cand = (v.nodes.iter())
        .find(|n| n.kind == "candidate")
        .ok_or("no candidate")?;
    let reports = ask(&v, &q(&cand.id, "reports", None))?;
    assert!(
        reports
            .ends
            .iter()
            .all(|e| e.class == Class::Observation && e.standing.is_none())
    );
    Ok(())
}

#[test]
fn an_unresolved_or_ambiguous_end_leaves_no_untold() -> TestResult {
    let w = example()?;
    std::fs::remove_file(w.kb.join(".writfold/tools/git.diff.toml"))?;
    let v = view(&w)?;
    // Another end is still a witness; a named one that is not found is unknown.
    assert_eq!(
        answer(&v, "agent:kb:reviewer", "grants", None)?.0,
        Fact::Met
    );
    for to in ["tool:kb:git.diff", "tool:kb:no.such"] {
        let a = ask(&v, &q("agent:kb:reviewer", "grants", Some(to)))?;
        assert_eq!(a.answer(), Fact::Unknown, "{to}");
        assert!(
            a.left
                .iter()
                .any(|(what, why)| what.ends_with("tool:*:git.diff") && why == "unresolved")
        );
    }
    let w = example()?;
    let path = w.code.join(".writfold/tools");
    std::fs::create_dir_all(&path)?;
    std::fs::write(path.join("repo.read.toml"), TOOL)?;
    let v = view(&w)?;
    let a = ask(
        &v,
        &q("agent:kb:reviewer", "grants", Some("tool:kb:repo.read")),
    )?;
    assert_eq!(a.answer(), Fact::Unknown);
    assert!(a.left.iter().any(|(_, why)| why == "ambiguous"));
    Ok(())
}

#[test]
fn an_unread_root_or_a_broken_file_leaves_no_untold() -> TestResult {
    let w = example()?;
    std::fs::write(w.kb.join(".writfold/skills/summarise.toml"), "schema = 1\n")?;
    let v = view(&w)?;
    let a = ask(&v, &q("agent:kb:reviewer", "needs", None))?;
    assert_eq!((a.answer(), a.whole), (Fact::Unknown, false));
    let w = example()?;
    let missing =
        writfold_kb::execution::build(&request(&w), Some("run-nope"), Some(w.code.as_path()))?;
    let a = ask(&missing, &q("run:run-nope", "reflection", None))?;
    assert_eq!(a.answer(), Fact::Unknown);
    Ok(())
}

#[test]
fn a_relation_the_view_has_not_is_refused() -> TestResult {
    let v = view(&example()?)?;
    let err = ask(&v, &q("agent:kb:reviewer", "calls", None))
        .err()
        .ok_or("taken")?;
    assert!(
        err.to_string().contains("not a relation of the view"),
        "{err}"
    );
    Ok(())
}

fn request(w: &World) -> writfold_kb::Request {
    w.request(Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: false,
    })
}

fn verb(w: &World, question: Option<Question>, json: bool) -> (String, u8) {
    let mut r = w.request(Verb::Agent(AgentVerb::View(ViewVerb {
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        question,
    })));
    r.json = json;
    outcome(&r)
}

#[test]
fn the_verb_prints_the_view_and_the_answer() -> TestResult {
    let w = walked()?;
    let (text, exit) = verb(&w, None, false);
    assert_eq!(exit, 0, "{text}");
    assert!(text.starts_with("view sha256:"), "{text}");
    assert!(
        text.contains("edge agent:kb:reviewer grants tool:kb:repo.read [resolved] declaration @")
    );
    assert!(text.contains("# scope calls whole=false left=1"), "{text}");
    let (json, _) = verb(&w, None, true);
    let normal: serde_json::Value = serde_json::from_str(&json)?;
    assert_eq!(normal["schema"], SCHEMA);
    assert_eq!(normal, writfold_kb::execution::json::to_json(&view(&w)?));
    let asked = Some(q("agent:kb:reviewer", "grants", Some("tool:kb:repo.read")));
    let (text, exit) = verb(&w, asked.clone(), false);
    assert_eq!(exit, 0, "{text}");
    assert!(
        text.starts_with(
            "ask agent:kb:reviewer grants tool:kb:repo.read scope=definitions answer=yes\n"
        ),
        "{text}"
    );
    assert!(text.contains("# coverage=complete answer=yes"), "{text}");
    let (json, _) = verb(&w, asked, true);
    let a: serde_json::Value = serde_json::from_str(&json)?;
    assert_eq!(
        (a["schema"].as_str(), a["answer"].as_str()),
        (Some(ANSWER), Some("yes"))
    );
    assert_eq!(a["ends"][0]["class"], "declaration");
    assert_eq!(a["snapshot"]["digest"], normal["snapshot"]["digest"]);
    let called = Some(q("agent:kb:reviewer", "called", None));
    let (text, exit) = verb(&w, called, false);
    assert_eq!(exit, 0, "{text}");
    assert!(
        text.contains("answer=unknown") && text.contains("left: observed-calls [unread]"),
        "{text}"
    );
    Ok(())
}
