//! #110: an unreadable revision leaves no trustworthy route, even if the
//! ordinary events alone would give a satisfied step or a complete plan.
#[path = "plan_revision_readers/guards.rs"]
mod guards;
#[path = "guard_status/helpers.rs"]
mod helpers;
#[path = "plan_revision_readers/projections.rs"]
mod projections;
mod support;

use helpers::{RUN, UNIT, check, current, definition, put};
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::error::KbError;
use writfold_kb::gate::GateVerb;
use writfold_kb::plan::PlanVerb;

fn call(w: &World, verb: Verb) -> TestResult<(String, u8)> {
    let mut request = w.request(verb);
    request.cwd = w.code.clone();
    request.budget = writfold_kb::MAX_BUDGET;
    match writfold_kb::run(&request) {
        Ok(out) => Ok((out.text, out.exit)),
        Err(KbError::Refused(why)) => Ok((why, 3)),
        Err(other) => Err(other.into()),
    }
}

fn passing() -> TestResult<World> {
    let w = world(&[])?;
    current(&w)?;
    definition(&w, "unit", UNIT)?;
    put(
        &w.kb.join(".writfold/plans/change.toml"),
        "schema = \"writfold-plan/1\"\nname = \"change\"\nsteps = [\"build: unit\", \"review:\"]\n",
    )?;
    let set = PlanVerb::Set {
        template: Some("change".into()),
        from: None,
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    };
    let (text, exit) = call(&w, Verb::Plan(set))?;
    assert_eq!(exit, 0, "{text}");
    assert_eq!(check(&w, "unit")?, 0);
    Ok(w)
}

fn complete() -> TestResult<World> {
    let w = passing()?;
    for _ in 0..2 {
        let advance = PlanVerb::Advance {
            about: Vec::new(),
            run: Some(RUN.into()),
            repo: Some(w.code.clone()),
        };
        let (text, exit) = call(&w, Verb::Plan(advance))?;
        assert_eq!(exit, 0, "{text}");
    }
    Ok(w)
}

fn truncate_revision(w: &World) -> TestResult {
    let name = format!("revise-{}.json", "a".repeat(64));
    let path = w.kb.join(format!("runs/{RUN}/plan/{name}"));
    std::fs::write(path, r#"{"schema":"writfold-plan-revision/1","#)?;
    Ok(())
}

fn no_route(text: &str) {
    for claim in [
        "plan complete",
        "plan: complete",
        "summary=complete",
        "[current]",
        "current=change#1/",
        "next: writfold kb plan advance",
    ] {
        assert!(!text.contains(claim), "unsafe {claim}: {text}");
    }
}

fn status(w: &World) -> Verb {
    Verb::Plan(PlanVerb::Status {
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        gates: false,
    })
}

fn refused_status(w: &World) -> TestResult {
    truncate_revision(w)?;
    let (text, exit) = call(w, status(w))?;
    assert_eq!(exit, 3, "{text}");
    assert!(
        text.contains("revision") || text.contains("revise-"),
        "{text}"
    );
    no_route(&text);
    Ok(())
}

#[test]
fn plan_status_withholds_the_next_step() -> TestResult {
    let w = passing()?;
    let (text, exit) = call(&w, status(&w))?;
    assert_eq!(exit, 0, "{text}");
    assert!(
        text.contains("plan advance") && text.contains("unit [satisfied]"),
        "{text}"
    );
    refused_status(&w)
}

#[test]
fn plan_status_withholds_completion() -> TestResult {
    let w = complete()?;
    let (text, exit) = call(&w, status(&w))?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("summary=complete"), "{text}");
    refused_status(&w)
}

#[test]
fn gate_status_cannot_certify_the_old_inventory() -> TestResult {
    let w = complete()?;
    let verb = Verb::Gate(GateVerb::Status {
        about: Vec::new(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    });
    let (text, exit) = call(&w, verb.clone())?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("gate unit [satisfied]"), "{text}");
    truncate_revision(&w)?;
    let (text, exit) = call(&w, verb)?;
    assert_eq!(exit, 3, "{text}");
    assert!(!text.contains("gate unit [satisfied]"), "{text}");
    Ok(())
}

#[test]
fn gate_lines_cannot_supply_a_clean_commit_message() -> TestResult {
    let w = complete()?;
    let verb = Verb::Gate(GateVerb::Lines {
        about: Vec::new(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    });
    let (text, exit) = call(&w, verb.clone())?;
    assert_eq!(exit, 0, "{text}");
    assert!(
        text.contains("unit: satisfied") && text.contains("plan complete"),
        "{text}"
    );
    truncate_revision(&w)?;
    let (text, exit) = call(&w, verb)?;
    assert_eq!(exit, 3, "{text}");
    assert!(!text.contains("unit: satisfied"), "{text}");
    no_route(&text);
    Ok(())
}

#[test]
fn check_refuses_the_plan_and_gates_independently() -> TestResult {
    let w = complete()?;
    let verb = Verb::Check { scope: None };
    let (text, _) = call(&w, verb.clone())?;
    for part in ["plan", "gates"] {
        assert!(text.contains(&format!("check {part} [clean]")), "{text}");
    }
    truncate_revision(&w)?;
    let (text, exit) = call(&w, verb)?;
    assert_eq!(exit, 3, "{text}");
    for part in ["plan", "gates"] {
        assert!(text.contains(&format!("check {part} [refused]")), "{text}");
    }
    no_route(&text);
    Ok(())
}

fn position(w: World, verb: Verb, expected: &str) -> TestResult {
    let (text, exit) = call(&w, verb.clone())?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains(expected), "{text}");
    for damage in [truncate_revision, projections::malformed_revision] {
        damage(&w)?;
        let (text, exit) = call(&w, verb.clone())?;
        no_route(&text);
        assert_eq!(exit, 2, "{text}");
        for part in ["coverage=partial", "revision", "checkpoint", RUN] {
            assert!(text.contains(part), "missing {part}: {text}");
        }
        assert!(!text.contains("gate unit [satisfied]"), "{text}");
        assert!(!text.contains("planned=0"), "{text}");
    }
    Ok(())
}

#[test]
fn resume_withholds_the_next_step() -> TestResult {
    position(
        passing()?,
        Verb::Resume {
            run: Some(RUN.into()),
        },
        "plan advance",
    )
}

#[test]
fn resume_withholds_completion() -> TestResult {
    position(
        complete()?,
        Verb::Resume {
            run: Some(RUN.into()),
        },
        "plan complete",
    )
}

fn runs() -> Verb {
    Verb::Runs {
        open: true,
        project: None,
        plan: true,
        key: None,
    }
}

#[test]
fn runs_plan_withholds_the_current_path() -> TestResult {
    position(passing()?, runs(), "current=change#1/build")
}

#[test]
fn runs_plan_withholds_completion() -> TestResult {
    position(complete()?, runs(), "plan: complete")
}
