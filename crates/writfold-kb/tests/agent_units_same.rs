//! `delivery:` references read the run's candidates once per call (#254):
//! the answers are the same bytes as when each reference listed the run
//! itself. The goldens were blessed before the change; a ready report, a
//! withdrawn one, two reports naming one invocation and a candidate that
//! is not there each keep their standing in `gate cover --from` and in
//! `gate status`.
mod agent_support;
#[path = "plan_deliver/helpers.rs"]
mod helpers;
mod support;

mod units_support;

use agent_support::outcome;
use helpers::{RUN, golden};
use support::{NOW, TestResult, World};
use units_support::{report, scope, status, world};
use writfold_kb::Verb;
use writfold_kb::deliver::DeliverVerb;
use writfold_kb::gate::GateVerb;
use writfold_kb::gate::checklist::{Batch, Rows};

/// Record the JSON lines `text` through `--from FILE` at `at`.
fn batch(w: &World, text: &str, at: i64) -> TestResult<(String, u8)> {
    let file = w.base.join(format!("rows-{at}.jsonl"));
    std::fs::write(&file, text)?;
    let verb = GateVerb::CoverBatch(Batch {
        gate: "pair-review".into(),
        from: Rows::File(file),
        by: "agent".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    });
    let mut request = w.request(Verb::Gate(verb));
    request.now = Some(at);
    Ok(outcome(&request))
}

fn row(unit: &str, candidate: &str) -> String {
    format!(
        "{{\"item\":\"{unit}\",\"outcome\":\"supported\",\"refs\":[\"delivery:{candidate}\"]}}\n"
    )
}

/// The invocation candidate `c` names.
fn invocation_of(w: &World, c: &str) -> TestResult<String> {
    let path =
        w.kb.join(format!("runs/{RUN}/deliveries/{c}/delivery.json"));
    let value: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path)?)?;
    Ok((value.get("invocation").and_then(|v| v.as_str()))
        .ok_or("no invocation")?
        .to_owned())
}

/// A second report with other bytes naming `invocation`.
fn second(w: &World, invocation: String, at: i64) -> TestResult {
    let from = w.base.join(format!("second-{at}.md"));
    std::fs::write(&from, "Only one record agrees.\n")?;
    let p = writfold_kb::deliver::candidate::Prepare {
        parts: Vec::new(),
        mode: "review".into(),
        from,
        audience: None,
        destination: None,
        run: Some(RUN.into()),
        invocation: Some(invocation),
    };
    assert_eq!(helpers::deliver(w, DeliverVerb::Prepare(p), at)?.1, 0);
    Ok(())
}

#[test]
fn delivery_references_answer_as_before() -> TestResult {
    let w = world()?;
    scope(&w)?;
    let units = ["a~b", "a~c", "b~c", "d~e"];
    let mut cands = Vec::new();
    for (n, unit) in units.iter().enumerate() {
        cands.push(report(&w, unit, "The two records agree.\n", 10 + n as i64)?);
    }
    let text: String = (units.iter().zip(&cands))
        .take(3)
        .map(|(u, c)| row(u, c))
        .collect();
    let (out, exit) = batch(&w, &text, NOW + 100)?;
    golden("units-same-cover.txt", &out, exit)?;
    let [ab, ac, _, de] = cands.as_slice() else {
        return Err("four reports".into());
    };
    // a~b's report is withdrawn; a second report names a~c's invocation.
    let withdraw = DeliverVerb::Withdraw {
        candidate: Some(ab.clone()),
        reason: "superseded".into(),
        by: "owner".into(),
        run: Some(RUN.into()),
        mode: None,
    };
    assert_eq!(helpers::deliver(&w, withdraw, NOW + 110)?.1, 0);
    second(&w, invocation_of(&w, ac)?, NOW + 120)?;
    golden("units-same-status.txt", &status(&w), 0)?;
    // Each refused row names its line and the standing it read.
    let refused = [("a~b", ab.as_str()), ("a~c", ac), ("d~e", "nope")];
    for (n, (unit, c)) in refused.into_iter().enumerate() {
        let (out, exit) = batch(&w, &row(unit, c), NOW + 130 + n as i64)?;
        golden(&format!("units-same-refused-{n}.txt"), &out, exit)?;
    }
    let (out, exit) = batch(&w, &row("d~e", de), NOW + 140)?;
    golden("units-same-last.txt", &out, exit)
}
