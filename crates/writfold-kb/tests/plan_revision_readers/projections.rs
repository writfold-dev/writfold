//! An unreadable route is not a reason to drop other facts or to infer
//! there were never any step bindings.
#[path = "../plan_deliver/helpers.rs"]
mod delivery;

use super::helpers::{UNIT, check, current, put};
use super::support::{NOW, TestResult, World, git, world};
use super::{RUN, call, complete, no_route, passing};
use writfold_kb::Verb;
use writfold_kb::deliver::DeliverVerb;

// Syntactically valid JSON so that index coverage alone cannot flag the gap.
pub(super) fn malformed_revision(w: &World) -> TestResult {
    let name = format!("revise-{}.json", "a".repeat(64));
    put(
        &w.kb.join(format!("runs/{RUN}/plan/{name}")),
        r#"{"schema":"writfold-plan-revision/1"}"#,
    )
}

#[test]
fn strict_handoff_needs_no_route() -> TestResult {
    let w = world(&[])?;
    current(&w)?;
    put(&w.code.join(".writfold/gates/unit.toml"), UNIT)?;
    put(
        &w.code.join(".writfold/handoff.toml"),
        "schema = \"writfold-handoff/1\"\nrequired = [\"unit\"]\n",
    )?;
    git(&w.code, &["add", ".writfold"])?;
    git(&w.code, &["commit", "-qm", "policy"])?;
    assert_eq!(check(&w, "unit")?, 0);
    malformed_revision(&w)?;
    let (text, exit) = call(
        &w,
        Verb::Handoff {
            policy: "HEAD".into(),
            candidate: "HEAD".into(),
            repo: Some(w.code.clone()),
            run: Some(RUN.into()),
        },
    )?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("handoff unit [accepted]"), "{text}");
    Ok(())
}

#[test]
fn packet_keeps_checkpoint_but_is_not_complete() -> TestResult {
    let w = complete()?;
    malformed_revision(&w)?;
    let (text, exit) = call(
        &w,
        Verb::Packet {
            run: Some(RUN.into()),
        },
    )?;
    assert_eq!(exit, 2, "{text}");
    no_route(&text);
    for part in [
        "packet=partial",
        "revision",
        "checkpoint",
        "1 input(s) did not read",
    ] {
        assert!(text.contains(part), "missing {part}: {text}");
    }
    Ok(())
}

#[test]
fn runs_idle_needs_a_position_only_with_plan() -> TestResult {
    let w = passing()?;
    malformed_revision(&w)?;
    for plan in [true, false] {
        let mut request = w.request(Verb::RunsIdle {
            age: 60,
            age_text: "1m".into(),
            project: None,
            plan,
        });
        request.now = Some(NOW + 3600);
        let (text, exit) = w.run(&request)?;
        assert_eq!(exit, if plan { 2 } else { 0 }, "{text}");
        assert!(text.contains(RUN) && text.contains("idle:"), "{text}");
        assert_eq!(text.contains("revision"), plan, "{text}");
        assert_eq!(text.contains("coverage=partial"), plan, "{text}");
        no_route(&text);
    }
    Ok(())
}

#[test]
fn policy_and_timeline_keep_independent_rows() -> TestResult {
    let w = passing()?;
    malformed_revision(&w)?;
    for (verb, facts) in [
        (Verb::Policy, ["gate unit", "policy=unknown"]),
        (
            Verb::Timeline { target: RUN.into() },
            ["checkpoint", "checkpoints="],
        ),
    ] {
        let (text, exit) = call(&w, verb)?;
        assert_eq!(exit, 2, "{text}");
        for part in facts.into_iter().chain(["coverage=partial", "revision"]) {
            assert!(text.contains(part), "missing {part}: {text}");
        }
        no_route(&text);
    }
    Ok(())
}

#[test]
fn binding_failure_does_not_unbind_or_hide_a_candidate() -> TestResult {
    let w = delivery::fixture()?;
    delivery::set(&w, "two")?;
    let id = delivery::prepare(&w, "pr-comment", delivery::CLEAN, NOW + 60)?;
    delivery::check(&w, &id, NOW + 120)?;
    let (text, exit) = delivery::advance(&w)?;
    assert_eq!(exit, 0, "{text}");
    let (text, _) = delivery::deliver_status(&w)?;
    assert!(text.contains("bound to two#1/first [done]"), "{text}");
    malformed_revision(&w)?;
    let (text, exit) = delivery::deliver_status(&w)?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains(&id) && text.contains("revision"), "{text}");
    no_route(&text);
    for candidate in [Some(id.clone()), None] {
        let verb = DeliverVerb::Withdraw {
            candidate,
            reason: "not meant".into(),
            by: "author".into(),
            run: Some(RUN.into()),
            mode: None,
        };
        let (text, exit) = call(&w, Verb::Deliver(verb))?;
        assert_eq!(exit, 3, "{text}");
        assert!(text.contains("revision"), "{text}");
    }
    let payload = DeliverVerb::Payload {
        candidate: Some(id),
        to: None,
        part: None,
        run: Some(RUN.into()),
        mode: None,
    };
    let (text, exit) = call(&w, Verb::Deliver(payload))?;
    assert_eq!(exit, 0, "{text}");
    assert_eq!(text, delivery::CLEAN);
    Ok(())
}

#[path = "../checklist/mod.rs"]
mod checklist;

#[test]
fn gate_cover_rechecks_the_route_before_publishing() -> TestResult {
    use std::path::PathBuf;
    use std::sync::OnceLock;
    use writfold_kb::error::KbError;
    use writfold_kb::gate::checklist::Outcome;
    use writfold_kb::write::Step;

    static PATH: OnceLock<PathBuf> = OnceLock::new();
    fn obstruct(step: Step) {
        if step == Step::Locked
            && let Some(path) = PATH.get()
        {
            assert!(std::fs::write(path, "{}").is_ok());
        }
    }

    let w = passing()?;
    checklist::define(&w.kb)?;
    let dir = w.kb.join(format!("runs/{RUN}"));
    let file = dir.join(format!("plan/revise-{}.json", "a".repeat(64)));
    PATH.set(file.clone())
        .map_err(|path| format!("already configured; could not set {path:?}"))?;
    let verb = checklist::cover_verb(&w.code, "errors", Outcome::Supported, &["gate:unit"]);
    let mut request = w.request(Verb::Gate(verb));
    request.probe = obstruct;
    let result = writfold_kb::run(&request);
    assert!(file.exists(), "did not reach publication");
    assert!(matches!(result, Err(KbError::Refused(why)) if why.contains("revision")));
    assert!(!dir.join("covers").exists());
    Ok(())
}

#[test]
fn missing_route_is_not_a_whole_execution_scope() -> TestResult {
    use writfold_core::guard::Fact;
    let w = passing()?;
    let request = w.request(Verb::Resume {
        run: Some(RUN.into()),
    });
    let read = || writfold_kb::execution::build(&request, Some(RUN), Some(&w.code));
    let evidence = |e: &writfold_kb::execution::Edge| e.rel == "stands-on";
    assert_eq!(read()?.any("run", evidence), Fact::Met);
    malformed_revision(&w)?;
    let view = read()?;
    assert!(!view.whole("run"));
    assert_eq!(view.any("run", evidence), Fact::Unknown);
    assert!(!view.nodes.iter().any(|n| n.kind == "step"));
    assert!(
        view.left
            .iter()
            .any(|l| l.scope == "run" && l.why.contains("revision"))
    );
    Ok(())
}
