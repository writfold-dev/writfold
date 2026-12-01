//! Which file decides a run's state (#270): the sidecar when it is there,
//! the manifest's word only without one, as the proved
//! `writfold_core::runs::state` answers; a sidecar that cannot be read
//! makes the run read `other`, flagged `!sidecar-unreadable`, never open.
mod support;

use support::{TestResult, World, world};
use writfold_kb::Verb;

const RUN: &str = "run-20261101T090000Z-a1b2c3";

fn sidecar(w: &World, text: &str) -> TestResult {
    std::fs::write(w.kb.join("runs").join(RUN).join("writfold-run.json"), text)?;
    Ok(())
}

fn listed(w: &World) -> TestResult<String> {
    let verb = Verb::Runs {
        open: false,
        project: None,
        plan: false,
        key: None,
    };
    let (text, _) = w.run(&w.request(verb))?;
    Ok(text
        .lines()
        .filter(|l| l.contains(RUN))
        .collect::<Vec<_>>()
        .join("\n"))
}

#[test]
fn an_unreadable_sidecar_reads_other_and_is_flagged() -> TestResult {
    for bad in ["not json", "[1, 2]", "{\"state\": 7}"] {
        let w = world(&[])?;
        sidecar(&w, bad)?;
        let row = listed(&w)?;
        assert!(row.contains("!sidecar-unreadable"), "{bad}: {row}");
        assert!(row.contains("other"), "{bad}: {row}");
        assert!(!row.contains("open"), "{bad}: {row}");
    }
    Ok(())
}

#[test]
fn a_sidecar_without_a_state_says_nothing_of_it() -> TestResult {
    let w = world(&[])?;
    let before = listed(&w)?;
    sidecar(&w, "{\"schema\": \"writfold-run/1\"}")?;
    let row = listed(&w)?;
    assert!(!row.contains("sidecar-unreadable"), "{row}");
    assert_eq!(row, before);
    Ok(())
}

#[test]
fn the_sidecar_decides_over_the_manifest() -> TestResult {
    let w = world(&[])?;
    sidecar(&w, "{\"state\": \"closed\"}")?;
    assert!(listed(&w)?.contains("closed"));
    sidecar(&w, "{\"state\": \"parked\"}")?;
    let row = listed(&w)?;
    assert!(
        row.contains("parked") && row.contains("vocab=unknown"),
        "{row}"
    );
    Ok(())
}
