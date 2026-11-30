//! `gate cover --from` over generated units (#224): rows naming pair units
//! and `delivery:` references are recorded in one write plan; one bad row
//! writes nothing and names its line. The timing test (opt in with
//! `WRITFOLD_KB_TIMING=1 … --nocapture`) covers 2,016 units in one call and reads
//! `gate status` over them, for the numbers in docs/guide/research.md.
mod agent_support;
#[path = "plan_deliver/helpers.rs"]
mod helpers;
mod support;

mod units_support;

use agent_support::outcome;
use helpers::RUN;
use support::{NOW, TestResult, World};
use units_support::{members, report, scope, status, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;
use writfold_kb::gate::checklist::{Batch, Rows};

/// Record the JSON lines `text` through `--from FILE`.
fn batch(w: &World, text: &str) -> TestResult<(String, u8)> {
    let file = w.base.join("rows.jsonl");
    std::fs::write(&file, text)?;
    let verb = GateVerb::CoverBatch(Batch {
        gate: "pair-review".into(),
        from: Rows::File(file),
        by: "agent".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    });
    let mut request = w.request(Verb::Gate(verb));
    request.now = Some(NOW + 100);
    Ok(outcome(&request))
}

fn row(unit: &str, candidate: &str) -> String {
    format!(
        "{{\"item\":\"{unit}\",\"outcome\":\"supported\",\"refs\":[\"delivery:{candidate}\"]}}\n"
    )
}

#[test]
fn from_rows_name_units_and_delivery_references_in_one_plan() -> TestResult {
    let w = world()?;
    scope(&w)?;
    let units = ["a~b", "a~c", "d~e"];
    let mut text = String::new();
    for (n, unit) in units.iter().enumerate() {
        let c = report(&w, unit, "The two records agree.\n", 10 + n as i64)?;
        text.push_str(&row(unit, &c));
    }
    // A bad unit name on line 2: nothing is written, and the line is named.
    let bad = text.replacen("\"a~c\"", "\"a~z\"", 1);
    let (refused, exit) = batch(&w, &bad)?;
    assert_eq!(exit, 3, "{refused}");
    assert!(refused.contains("--from line 2: item a~z"), "{refused}");
    assert!(status(&w).contains("checklist 0/10 units covered"));
    let (out, exit) = batch(&w, &text)?;
    assert_eq!(exit, 0, "{out}");
    let shown = status(&w);
    assert!(shown.contains("checklist 3/10 units covered"), "{shown}");
    Ok(())
}

/// Opt in with `WRITFOLD_KB_TIMING=1` (about 75 minutes): the unit gate
/// counts an ignored test as skipped, so this one returns at once without it.
#[test]
fn timing_one_call_over_2016_units() -> TestResult {
    if std::env::var_os("WRITFOLD_KB_TIMING").is_none() {
        return Ok(());
    }
    let w = world()?;
    let ids: Vec<String> = (0..64).map(|i| format!("m{i:02}")).collect();
    members(&w, &ids.iter().map(String::as_str).collect::<Vec<_>>())?;
    scope(&w)?;
    // Each unit takes only its own report, prepared `--for` it.
    let mut text = String::new();
    let mut n = 10;
    let made = std::time::Instant::now();
    for a in 0..64 {
        for b in (a + 1)..64 {
            let unit = format!("m{a:02}~m{b:02}");
            let c = report(&w, &unit, "The two records agree.\n", n)?;
            n += 1;
            text.push_str(&row(&unit, &c));
        }
    }
    println!("2016 reports made in {:?}", made.elapsed());
    let started = std::time::Instant::now();
    let (out, exit) = batch(&w, &text)?;
    let cover = started.elapsed();
    let started = std::time::Instant::now();
    let shown = status(&w);
    let read = started.elapsed();
    println!("cover --from 2016 rows: exit {exit} in {cover:?}; gate status in {read:?}");
    println!("{}", out.lines().last().unwrap_or_default());
    println!(
        "{}",
        shown
            .lines()
            .find(|l| l.contains("checklist"))
            .unwrap_or_default()
    );
    Ok(())
}
