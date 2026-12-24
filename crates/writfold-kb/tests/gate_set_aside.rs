//! `gate set-aside` (#240): an invalid filing set aside on the record no
//! longer keeps the run's gates from reading clean, and the row says who
//! and why; a filing that reads is refused and the refusal names `gate
//! waive`; editing the file makes it count again and the statement reads
//! `spent`. Without any set-aside a run reads as before.
mod checklist;
mod support;

use checklist::{RUN, UNIT, gate, put, run_unit, status};
use support::{TestResult, World, world};
use writfold_kb::gate::GateVerb;
use writfold_kb::gate::set_aside_verb::SetAsideArgs;

fn set_aside(w: &World, files: &[&str]) -> TestResult<(String, u8)> {
    gate(
        w,
        GateVerb::SetAside(SetAsideArgs {
            files: files.iter().map(|f| (*f).to_owned()).collect(),
            reason: "written before v0.6.0-dev.19".into(),
            by: "owner".into(),
            run: Some(RUN.into()),
        }),
    )
}

fn lines(w: &World) -> TestResult<String> {
    let (text, _) = gate(
        w,
        GateVerb::Lines {
            about: Vec::new(),
            run: Some(RUN.into()),
            repo: Some(w.code.clone()),
        },
    )?;
    Ok(text)
}

#[test]
fn an_invalid_receipt_set_aside_stops_holding_the_gates() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/gates/unit.toml"), UNIT)?;
    let old = format!("runs/{RUN}/gates/unit-20261101T000000Z-aaaaaa.json");
    put(&w.kb.join(&old), "{\"schema\": \"writfold-receipt/1\"}\n")?;
    let text = lines(&w)?;
    assert!(
        text.contains("invalid receipts or definitions: 1"),
        "{text}"
    );
    // Set aside without a valid pass: still open, but the file no longer counts.
    let (said, exit) = set_aside(&w, &[&old])?;
    assert_eq!(exit, 0, "{said}");
    let (text, _) = status(&w)?;
    assert!(
        text.contains("!set-aside") && text.contains("set aside by owner"),
        "{text}"
    );
    assert!(
        text.contains(" invalid=1 ") && text.contains(" set_aside=1"),
        "{text}"
    );
    assert!(text.contains("gate unit [open]"), "{text}");
    run_unit(&w)?;
    let text = lines(&w)?;
    assert!(!text.contains("invalid receipts"), "{text}");
    assert!(text.contains("2 of 2") || text.contains("1 of 1"), "{text}");
    // A filing that reads is refused, naming gate waive.
    let dir = w.kb.join(format!("runs/{RUN}/gates"));
    let valid = (std::fs::read_dir(&dir)?.flatten())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|n| !n.contains("aaaaaa"))
        .ok_or("no valid receipt")?;
    let refused = match set_aside(&w, &[&valid]) {
        Ok((t, code)) => format!("exit {code}: {t}"),
        Err(e) => e.to_string(),
    };
    assert!(
        refused.contains("reads; a filing that reads is judged") && refused.contains("gate waive"),
        "{refused}"
    );
    // Editing the set-aside file makes it count again; the statement is spent.
    put(
        &w.kb.join(&old),
        "{\"schema\": \"writfold-receipt/1\", \"edited\": true}\n",
    )?;
    let text = lines(&w)?;
    assert!(
        text.contains("invalid receipts or definitions: 1"),
        "{text}"
    );
    let (text, _) = status(&w)?;
    assert!(
        text.contains("[spent]") && !text.contains("set_aside="),
        "{text}"
    );
    Ok(())
}
