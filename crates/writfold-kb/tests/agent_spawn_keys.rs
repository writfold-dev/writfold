//! `fuel` and `tree` on an agent profile (#531): what a spawned child gets.
//! Both are optional and join the closure digest only when written, so a
//! file without them keeps the digest it had; both are checked at lint.
mod agent_support;
#[path = "plan_deliver/helpers.rs"]
mod helpers;
mod support;

use agent_support::{AGENT, setup};
use helpers::put;
use support::{TestResult, World};
use writfold_kb::Verb;

fn digest(w: &World) -> TestResult<String> {
    let mut r = w.request(Verb::Agent(writfold_kb::agents::AgentVerb::Inspect(
        writfold_kb::agents::Inspect {
            id: "reviewer".into(),
            repo: None,
        },
    )));
    r.json = true;
    let v: serde_json::Value = serde_json::from_str(&writfold_kb::run(&r)?.text)?;
    Ok(v["trailer"]["digest"].as_str().unwrap_or("").to_owned())
}

fn lint(w: &World) -> TestResult<u8> {
    let request = w.request(Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: false,
        rename: None,
    });
    Ok(writfold_kb::run(&request)?.exit)
}

fn with(w: &World, extra: &str) -> TestResult {
    put(
        w,
        ".writfold/agents/reviewer.toml",
        &AGENT.replace("model =", &format!("{extra}\nmodel =")),
    )
}

#[test]
fn fuel_and_tree_are_behaviour_only_when_written() -> TestResult {
    let w = setup()?;
    let plain = digest(&w)?;
    with(&w, "fuel = 8")?;
    let fueled = digest(&w)?;
    assert_ne!(fueled, plain);
    with(&w, "tree = \"own\"")?;
    let own = digest(&w)?;
    assert_ne!(own, plain);
    assert_ne!(own, fueled);
    with(&w, "tree = \"shared\"")?;
    assert_ne!(digest(&w)?, own);
    put(&w, ".writfold/agents/reviewer.toml", AGENT)?;
    assert_eq!(digest(&w)?, plain, "removing the keys returns the digest");
    Ok(())
}

#[test]
fn a_bad_fuel_or_tree_is_a_lint_error_at_its_value() -> TestResult {
    let w = setup()?;
    for bad in [
        "fuel = 0",
        "fuel = \"8\"",
        "fuel = 100000",
        "tree = \"elsewhere\"",
        "tree = 1",
    ] {
        with(&w, bad)?;
        assert_ne!(lint(&w)?, 0, "{bad} was accepted");
    }
    with(&w, "fuel = 8\ntree = \"own\"")?;
    assert_eq!(lint(&w)?, 0, "good values were refused");
    Ok(())
}

#[test]
fn askable_joins_the_digest_only_when_written_and_in_any_order() -> TestResult {
    let w = setup()?;
    let plain = digest(&w)?;
    with(&w, "askable = [\"network\", \"shell\"]")?;
    let asked = digest(&w)?;
    assert_ne!(asked, plain);
    with(&w, "askable = [\"shell\", \"network\"]")?;
    assert_eq!(digest(&w)?, asked, "the order of a set is not part of it");
    with(&w, "askable = []")?;
    let none = digest(&w)?;
    assert_ne!(none, plain, "naming nothing is not saying nothing");
    assert_ne!(none, asked);
    with(&w, "askable = [\"network\"]")?;
    assert_ne!(digest(&w)?, asked);
    put(&w, ".writfold/agents/reviewer.toml", AGENT)?;
    assert_eq!(digest(&w)?, plain);
    Ok(())
}

#[test]
fn a_bad_askable_is_a_lint_error_at_its_value() -> TestResult {
    let w = setup()?;
    for bad in [
        "askable = \"network\"",
        "askable = [\"teleport\"]",
        "askable = [\"network\", \"network\"]",
        "askable = [1]",
    ] {
        with(&w, bad)?;
        assert_ne!(lint(&w)?, 0, "{bad} was accepted");
    }
    with(&w, "askable = [\"network\", \"write\"]")?;
    assert_eq!(lint(&w)?, 0, "good values were refused");
    Ok(())
}
