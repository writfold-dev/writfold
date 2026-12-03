//! The execution view's fixture (#332): the agent example
//! (`fixtures/kb/agent-review/`) with its plan's one step also owing a
//! repository gate and relying on a KB record, walked by the fake worker
//! through prepare, report, checks, a statement, the gate and the advance.
#![allow(
    dead_code,
    reason = "shared by several test binaries; each one uses only part of it"
)]
use crate::agent_support::{invocations, outcome};
use crate::helpers::{self, RUN, put};
use crate::support::{NOW, TestResult, World, world};
use serde_json::Value;
use writfold_kb::Verb;
use writfold_kb::agents::AgentVerb;
use writfold_kb::agents::prepare::Prepare;
use writfold_kb::deliver::DeliverVerb;
use writfold_kb::execution::{self, View};
use writfold_kb::gate::GateVerb;
use writfold_kb::gate::statement::Kind;
use writfold_kb::plan::PlanVerb;

pub const PLAN: &str = "schema = \"writfold-plan/1\"\nname = \"claims-review\"\nsteps = [\n  \"review: deliver:claims-report unit premise=HBR-101\",\n]\n";
pub const UNIT: &str = "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"true\"]\ntimeout_seconds = 30\nscope = [\"src/ledger.rs\"]\n";

/// The example with the plan set and the task written.
pub fn example() -> TestResult<World> {
    let w = world(&["agent-review"])?;
    put(&w, ".writfold/plans/claims-review.toml", PLAN)?;
    put(&w, ".writfold/gates/unit.toml", UNIT)?;
    let (text, exit) = helpers::set(&w, "claims-review")?;
    assert_eq!(exit, 0, "{text}");
    std::fs::write(
        w.base.join("task.md"),
        "Review PR 42: \"batching halves flush time\".\n",
    )?;
    Ok(w)
}

/// `agent prepare` for the reviewer; the new invocation's ID.
pub fn prepare(w: &World) -> TestResult<String> {
    let verb = Verb::Agent(AgentVerb::Prepare(Prepare {
        id: "reviewer".into(),
        input: "task.md".into(),
        out: "pkg".into(),
        retry_of: None,
        by: Some("harness".into()),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        for_item: None,
    }));
    let before = invocations(w);
    let (text, exit) = outcome(&w.request(verb));
    assert_eq!(exit, 0, "{text}");
    let new = invocations(w).into_iter().find(|i| !before.contains(i));
    Ok(new
        .ok_or("no invocation")?
        .trim_end_matches(".json")
        .to_owned())
}

/// The fake worker reads the package and writes its report; the report
/// is delivered against the invocation, checked and read by a person.
pub fn report(w: &World, id: &str) -> TestResult<String> {
    let status = std::process::Command::new("sh")
        .arg(w.kb.join("worker.sh"))
        .arg(w.base.join("pkg"))
        .arg(w.base.join("report.md"))
        .status()?;
    assert!(status.success());
    let before = helpers::ids(w)?;
    let p = writfold_kb::deliver::candidate::Prepare {
        parts: Vec::new(),
        mode: "claims-report".into(),
        from: w.base.join("report.md"),
        audience: None,
        destination: None,
        run: Some(RUN.into()),
        invocation: Some(id.to_owned()),
    };
    let (text, exit) = helpers::deliver(w, DeliverVerb::Prepare(p), NOW + 10)?;
    assert_eq!(exit, 0, "{text}");
    let c = (helpers::ids(w)?.into_iter()).find(|c| !before.contains(c));
    let c = c.ok_or("no candidate")?;
    helpers::check(w, &c, NOW + 20)?;
    helpers::say(w, Kind::Attested, &c, "report.read", NOW + 30)?;
    Ok(c)
}

pub fn run_gate(w: &World) -> TestResult {
    let verb = Verb::Gate(GateVerb::Run {
        id: "unit".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        record: None,
    });
    let (text, exit) = helpers::call(w, verb)?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}

/// The whole walk: prepared, reported, checked, attested, gated, advanced.
pub fn walked() -> TestResult<World> {
    let w = example()?;
    let id = prepare(&w)?;
    report(&w, &id)?;
    run_gate(&w)?;
    let (text, exit) = helpers::advance(&w)?;
    assert_eq!(exit, 0, "{text}");
    Ok(w)
}

/// The view of the run, with the subject repository.
pub fn view(w: &World) -> TestResult<View> {
    view_of(w, Some(RUN), Some(w.code.as_path()))
}

pub fn view_of(w: &World, run: Option<&str>, repo: Option<&std::path::Path>) -> TestResult<View> {
    let request = w.request(Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: false,
    });
    Ok(execution::build(&request, run, repo)?)
}

fn json_of(w: &World, verb: Verb) -> TestResult<Value> {
    let mut request = w.request(verb);
    request.json = true;
    Ok(serde_json::from_str(&outcome(&request).0)?)
}

pub fn plan_status(w: &World) -> TestResult<Value> {
    let verb = Verb::Plan(PlanVerb::Status {
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        gates: true,
    });
    json_of(w, verb)
}

pub fn gate_status(w: &World) -> TestResult<Value> {
    let verb = Verb::Gate(GateVerb::Status {
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    });
    json_of(w, verb)
}

pub fn inspect(w: &World) -> TestResult<Value> {
    let verb = Verb::Agent(AgentVerb::Inspect(writfold_kb::agents::Inspect {
        id: "reviewer".into(),
        repo: Some(w.code.clone()),
    }));
    json_of(w, verb)
}

/// The edge `from -rel-> to`, by the end of each identity.
pub fn edge<'a>(
    v: &'a View,
    from: &str,
    rel: &str,
    to: &str,
) -> Option<&'a writfold_kb::execution::Edge> {
    (v.edges.iter()).find(|e| e.from.ends_with(from) && e.rel == rel && e.to.ends_with(to))
}

/// A judged step's standing for one gate, as the view copied it.
pub fn judged<'a>(v: &'a View, step: &str, gate: &str) -> Option<&'a str> {
    let n = v.node(&format!("step:{RUN}:{step}"))?;
    (n.judgment.iter())
        .find(|(g, _)| g == gate)
        .map(|(_, s)| s.as_str())
}
