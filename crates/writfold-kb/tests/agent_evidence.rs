//! `evidence_from` naming an agent profile (#233): an item that names
//! `agent:reviewer` takes a worker's report whose invocation record names
//! the reviewer, unless it was prepared `--for` another item. A report of
//! another profile is refused with the profile named; a look that names
//! the reviewer is not a report; an undefined profile is `ref.undefined`.
mod agent_support;
#[path = "plan_deliver/helpers.rs"]
mod helpers;
mod support;

mod units_support;

use agent_support::{AGENT, outcome};
use helpers::{RUN, put};
use support::{NOW, TestResult, World};
use units_support::gate;
use writfold_core::checklist::Outcome;
use writfold_kb::Verb;
use writfold_kb::agents::AgentVerb;
use writfold_kb::agents::prepare::Prepare;
use writfold_kb::deliver::DeliverVerb;
use writfold_kb::gate::GateVerb;

const REVIEW: &str = "schema = \"writfold-gate/1\"\nid = \"review\"\nversion = 1\nclass = \"checklist\"\nscope = [\"src/**\"]\nitems = [\"errors: errors are handled\", \"tests: changed behaviour has a test\"]\nevidence_from = [\"errors: agent:reviewer\"]\n";
const GENERAL_MODE: &str = "schema = \"writfold-delivery-mode/1\"\nmode = \"general\"\nchecks = [\"invocation.bound\"]\nagent = \"general\"\n";

const PLAN: &str = "schema = \"writfold-plan/1\"\nname = \"claims-review\"\nsteps = [\n  \"review: deliver:review deliver:general review\",\n]\n";

fn set_up() -> TestResult<World> {
    let w = agent_support::setup()?;
    put(&w, ".writfold/gates/review.toml", REVIEW)?;
    put(&w, ".writfold/deliveries/review.toml", units_support::MODE)?;
    put(&w, ".writfold/plans/claims-review.toml", PLAN)?;
    put(
        &w,
        ".writfold/agents/general.toml",
        &AGENT.replace("id = \"reviewer\"", "id = \"general\""),
    )?;
    put(&w, ".writfold/deliveries/general.toml", GENERAL_MODE)?;
    helpers::set(&w, "claims-review")?;
    Ok(w)
}

/// Prepare `profile` for `for_item`, deliver a report under `mode` and
/// check it; returns the candidate.
fn report(
    w: &World,
    (profile, mode): (&str, &str),
    for_item: Option<&str>,
    n: i64,
) -> TestResult<String> {
    let before = agent_support::invocations(w);
    let verb = Verb::Agent(AgentVerb::Prepare(Prepare {
        id: profile.into(),
        input: "task.md".into(),
        out: format!("pkg-{n}").into(),
        retry_of: None,
        by: None,
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        for_item: for_item.map(str::to_owned),
    }));
    let (text, exit) = outcome(&w.request(verb));
    assert_eq!(exit, 0, "{text}");
    let id = (agent_support::invocations(w).into_iter())
        .find(|i| !before.contains(i))
        .ok_or("no invocation")?
        .trim_end_matches(".json")
        .to_owned();
    let from = w.base.join(format!("report-{n}.md"));
    std::fs::write(&from, "Errors are handled.\n")?;
    let cands = helpers::ids(w)?;
    let p = writfold_kb::deliver::candidate::Prepare {
        parts: Vec::new(),
        mode: mode.into(),
        from,
        audience: None,
        destination: None,
        run: Some(RUN.into()),
        invocation: Some(id),
    };
    assert_eq!(helpers::deliver(w, DeliverVerb::Prepare(p), NOW + n)?.1, 0);
    let c = (helpers::ids(w)?.into_iter())
        .find(|c| !cands.contains(c))
        .ok_or("no candidate")?;
    let (text, _) = helpers::check(w, &c, NOW + n)?;
    assert!(text.contains("invocation.bound [satisfied]"), "{text}");
    Ok(c)
}

fn cover(w: &World, item: &str, reference: &str) -> (String, u8) {
    gate(
        w,
        GateVerb::Cover(writfold_kb::gate::checklist::Cover {
            gate: "review".into(),
            item: item.into(),
            outcome: Outcome::Supported,
            references: vec![reference.to_owned()],
            reason: None,
            note: None,
            by: "agent".into(),
            run: Some(RUN.into()),
            repo: Some(w.code.clone()),
        }),
    )
}

#[test]
fn a_report_of_the_named_profile_covers_and_another_is_refused() -> TestResult {
    let w = set_up()?;
    // A forged session ledger says a reviewer was spawned: it is of the
    // reported class and the checklist never reads it.
    let ledger = w.kb.join(".git/writfold/sessions/forged.jsonl");
    std::fs::create_dir_all(ledger.parent().ok_or("parent")?)?;
    std::fs::write(
        &ledger,
        "{\"schema\":\"writfold-session-event/1\",\"event\":\"post-tool\",\"kind\":\"spawn\",\"actor\":\"main\",\"subject\":\"reviewer\"}\n",
    )?;
    let general = report(&w, ("general", "general"), None, 10)?;
    let (text, exit) = cover(&w, "errors", &format!("delivery:{general}"));
    assert_eq!(exit, 3, "{text}");
    assert!(
        text.contains("review.errors takes evidence from agent:reviewer (evidence_from @")
            && text.contains(&format!("delivery:{general} is a report of general")),
        "{text}"
    );
    let elsewhere = report(&w, ("reviewer", "review"), Some("review.tests"), 11)?;
    let (text, exit) = cover(&w, "errors", &format!("delivery:{elsewhere}"));
    assert_eq!(
        exit, 3,
        "a report prepared for another item covered: {text}"
    );
    let mine = report(&w, ("reviewer", "review"), Some("review.errors"), 12)?;
    let (text, exit) = cover(&w, "errors", &format!("delivery:{mine}"));
    assert_eq!(exit, 0, "{text}");
    let unbound = report(&w, ("reviewer", "review"), None, 13)?;
    let (text, exit) = cover(&w, "errors", &format!("delivery:{unbound}"));
    assert_eq!(exit, 0, "a reviewer report made for no item: {text}");
    let text = units_support::status(&w);
    assert!(text.contains("item: errors [supported]"), "{text}");
    Ok(())
}

#[test]
fn a_look_that_names_the_reviewer_is_not_a_report() -> TestResult {
    let w = set_up()?;
    put(
        &w,
        ".writfold/sources/note.toml",
        "schema = \"writfold-source/1\"\nkind = \"note\"\nfreshness = \"ttl\"\ndefault_ttl = \"1d\"\n",
    )?;
    let o = writfold_kb::write::observe::Observe {
        source: "note".into(),
        locator: "reviewed by agent:reviewer".into(),
        status: "ok".into(),
        item: Some("review.errors".into()),
        note: Some("the reviewer looked".into()),
        run: Some(RUN.into()),
        ..Default::default()
    };
    let out = writfold_kb::run(&w.request(Verb::Write(writfold_kb::write::Write::Observe(o))))?;
    let path = (out.text.lines())
        .find_map(|l| l.split("recorded ").nth(1))
        .and_then(|rest| rest.split(' ').next())
        .ok_or("no path")?
        .to_owned();
    let (text, exit) = cover(&w, "errors", &path);
    assert_eq!(exit, 3, "{text}");
    assert!(text.contains("none of the cited references does"), "{text}");
    Ok(())
}

#[test]
fn an_undefined_profile_is_ref_undefined() -> TestResult {
    let w = set_up()?;
    put(
        &w,
        ".writfold/gates/review.toml",
        &REVIEW.replace("agent:reviewer", "agent:reviwer"),
    )?;
    let mut request = w.request(Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: false,
        rename: None,
    });
    request.json = true;
    let (text, _) = outcome(&request);
    assert!(
        text.contains("ref.undefined") && text.contains("no agent profile reviwer is defined"),
        "{text}"
    );
    Ok(())
}

/// The recipe (#235): prepare, spawn (here a file copy of the package),
/// deliver with `--invocation`, cover. A report delivered without
/// `--invocation` never grounds, so it is refused as evidence.
#[test]
fn the_spawn_recipe_covers_and_a_report_without_invocation_is_refused() -> TestResult {
    let w = set_up()?;
    let from = w.base.join("report-loose.md");
    std::fs::write(&from, "Errors are handled.\n")?;
    let cands = helpers::ids(&w)?;
    let p = writfold_kb::deliver::candidate::Prepare {
        parts: Vec::new(),
        mode: "review".into(),
        from,
        audience: None,
        destination: None,
        run: Some(RUN.into()),
        invocation: None,
    };
    assert_eq!(helpers::deliver(&w, DeliverVerb::Prepare(p), NOW + 5)?.1, 0);
    let loose = (helpers::ids(&w)?.into_iter())
        .find(|c| !cands.contains(c))
        .ok_or("no candidate")?;
    helpers::check(&w, &loose, NOW + 5)?;
    let (text, exit) = cover(&w, "errors", &format!("delivery:{loose}"));
    assert_eq!(exit, 3, "{text}");
    assert!(
        text.contains(&format!("reference \"delivery:{loose}\" is not grounded")),
        "{text}"
    );
    // The recipe: the package the harness's spawn is handed is a copy.
    let c = report(&w, ("reviewer", "review"), Some("review.errors"), 20)?;
    let package = w.base.join("pkg-20");
    assert!(package.is_dir(), "no package at {}", package.display());
    let (text, exit) = cover(&w, "errors", &format!("delivery:{c}"));
    assert_eq!(exit, 0, "{text}");
    Ok(())
}
