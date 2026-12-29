//! Every filing that holds a scope digest says the digest's form: a
//! receipt, an attestation, a waiver, a checklist row. One of another form
//! is stale, and the reason given is the form and what to do, never that
//! the content changed: an older form is made again, a newer one needs a
//! newer Writfold here.
mod checklist;
mod support;

use checklist::{RUN, cover, define, gate, put, rows, run_unit, standing, status};
use support::form::{only, reform};
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::gate::checklist::Outcome;
use writfold_kb::gate::statement::Kind;
use writfold_kb::gate::{GateVerb, Say};

const NOTE: &str = "schema = \"writfold-gate/1\"\nid = \"note\"\nversion = 1\nclass = \"attested\"\nscope = [\"src/**\"]\n";

fn say(w: &World, kind: Kind, id: &str) -> TestResult {
    let say = GateVerb::Say(Say {
        kind,
        id: id.into(),
        text: "looked at it".into(),
        by: "owner".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    });
    let out = writfold_kb::run(&w.operator_request(Verb::Gate(say)))?;
    assert_eq!(out.exit, 0, "{}", out.text);
    Ok(())
}

/// The lines of gate `id`'s row in status text.
fn row(text: &str, id: &str) -> String {
    let mut lines = text
        .lines()
        .skip_while(|l| !l.starts_with(&format!("gate {id} [")));
    let head = lines.next().unwrap_or_default().to_owned();
    let rest: Vec<&str> = lines.take_while(|l| l.starts_with("  ")).collect();
    format!("{head}\n{}", rest.join("\n"))
}

fn receipt(w: &World) -> TestResult<std::path::PathBuf> {
    only(&w.kb.join(format!("runs/{RUN}/gates")))
}

#[test]
fn a_receipt_of_a_newer_form_asks_for_a_newer_writfold() -> TestResult {
    let w = world(&[])?;
    define(&w.kb)?;
    run_unit(&w)?;
    let (text, _) = status(&w)?;
    assert_eq!(standing(&text, "unit"), "satisfied", "{text}");
    reform(&receipt(&w)?, "scope", Some(3))?;
    let (text, _) = status(&w)?;
    let unit = row(&text, "unit");
    assert_eq!(standing(&text, "unit"), "stale", "{text}");
    assert!(
        unit.contains("this receipt's scope digest is of a newer form")
            && unit.contains("update Writfold here"),
        "{unit}"
    );
    assert!(
        !unit.contains("run the gate again") && !unit.contains("older form"),
        "{unit}"
    );
    let verb = GateVerb::Verify {
        receipt: receipt(&w)?.strip_prefix(&w.kb)?.display().to_string(),
        repo: None,
    };
    let (said, _) = gate(&w, verb)?;
    assert!(
        said.contains("[inconclusive]") && said.contains("newer form"),
        "{said}"
    );
    Ok(())
}

#[test]
fn a_waiver_and_an_attestation_of_the_form_before_say_so() -> TestResult {
    let w = world(&[])?;
    define(&w.kb)?;
    put(&w.kb.join(".writfold/gates/note.toml"), NOTE)?;
    say(&w, Kind::Waived, "unit")?;
    say(&w, Kind::Attested, "note")?;
    let (text, _) = status(&w)?;
    assert_eq!(standing(&text, "unit"), "waived", "{text}");
    assert_eq!(standing(&text, "note"), "attested", "{text}");
    assert!(!text.contains("form"), "{text}");
    let dir = w.kb.join(format!("runs/{RUN}/statements"));
    for entry in std::fs::read_dir(dir)?.flatten() {
        reform(&entry.path(), "content", None)?;
    }
    let (text, _) = status(&w)?;
    assert_ne!(standing(&text, "unit"), "waived", "{text}");
    assert_ne!(standing(&text, "note"), "attested", "{text}");
    let unit = row(&text, "unit");
    assert!(
        unit.contains("why: the waiver's scope digest is of an older form")
            && unit.contains("waive again"),
        "{unit}"
    );
    assert!(!unit.contains("for other content"), "{unit}");
    let note = row(&text, "note");
    assert!(
        note.contains("why: the attestation's scope digest is of an older form")
            && note.contains("attest again"),
        "{note}"
    );
    // Said again, each stands and nothing is said of a form.
    say(&w, Kind::Waived, "unit")?;
    say(&w, Kind::Attested, "note")?;
    let (text, _) = status(&w)?;
    assert_eq!(standing(&text, "unit"), "waived", "{text}");
    assert_eq!(standing(&text, "note"), "attested", "{text}");
    assert!(!text.contains("form"), "{text}");
    Ok(())
}

#[test]
fn a_waiver_for_other_content_is_still_said_as_that() -> TestResult {
    let w = world(&[])?;
    define(&w.kb)?;
    say(&w, Kind::Waived, "unit")?;
    std::fs::write(w.code.join("src/ledger.rs"), "pub fn other() {}\n")?;
    let (text, _) = status(&w)?;
    let unit = row(&text, "unit");
    assert!(
        unit.contains("why: a waiver exists, but for other content or another definition"),
        "{unit}"
    );
    assert!(!unit.contains("form"), "{unit}");
    // Under another definition the definition is the reason, whatever the
    // form of the digest.
    std::fs::write(w.code.join("src/ledger.rs"), "pub fn ledger() {}\n")?;
    let waiver = only(&w.kb.join(format!("runs/{RUN}/statements")))?;
    reform(&waiver, "content", None)?;
    let other = checklist::UNIT.replace("timeout_seconds = 30", "timeout_seconds = 31");
    put(&w.kb.join(".writfold/gates/unit.toml"), &other)?;
    let (text, _) = status(&w)?;
    let unit = row(&text, "unit");
    assert!(
        unit.contains("why: a waiver exists, but for other content or another definition"),
        "{unit}"
    );
    assert!(!unit.contains("form"), "{unit}");
    Ok(())
}

#[test]
fn a_checklist_row_of_the_form_before_says_so() -> TestResult {
    let w = world(&[])?;
    define(&w.kb)?;
    cover(&w, "perf", Outcome::NotApplicable, &[])?;
    let (text, _) = status(&w)?;
    assert!(!text.contains("form"), "{text}");
    // A row of this form whose content changed is said as that.
    let batch = w.code.join("src/batch.rs");
    let was = std::fs::read(&batch)?;
    std::fs::write(&batch, "pub fn other() {}\n")?;
    let (text, _) = status(&w)?;
    let review = row(&text, "review");
    assert!(
        review.contains("the content in scope changed since this row") && !review.contains("form"),
        "{text}"
    );
    std::fs::write(&batch, was)?;
    let row_file = rows(&w.kb)?.pop().ok_or("no row")?;
    reform(&row_file, "content", None)?;
    let (text, _) = status(&w)?;
    let review = row(&text, "review");
    assert!(
        review.contains("this row's scope digest is of an older form")
            && review.contains("cover it again"),
        "{text}"
    );
    assert!(!review.contains("content in scope changed"), "{review}");
    Ok(())
}

#[test]
fn a_row_cannot_rest_on_a_receipt_of_another_form_and_is_told_which() -> TestResult {
    let w = world(&[])?;
    define(&w.kb)?;
    run_unit(&w)?;
    let file = receipt(&w)?;
    let cited = file.strip_prefix(&w.kb)?.display().to_string();
    cover(&w, "errors", Outcome::Supported, &[&cited])?;
    reform(&file, "scope", None)?;
    let why = match cover(&w, "record", Outcome::Supported, &[&cited]) {
        Ok(out) => format!("not refused: {}", out.text),
        Err(e) => e.to_string(),
    };
    assert!(why.contains("is not grounded (older-form)"), "{why}");
    support::form::reform_again(&file, 3)?;
    let why = match cover(&w, "record", Outcome::Supported, &[&cited]) {
        Ok(out) => format!("not refused: {}", out.text),
        Err(e) => e.to_string(),
    };
    assert!(why.contains("is not grounded (newer-form)"), "{why}");
    Ok(())
}
