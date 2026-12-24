//! Records written by an earlier release (#227; assurance.md, "Records
//! from an earlier release"): a gate receipt or a statement without `seq`
//! is invalid and counts for nothing (#496); a decision without
//! `accepted_revision` reads as before. (The delivery check receipt and
//! the delivery manifest are tested beside their records.)
mod support;

use sha2::{Digest, Sha256};
use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::gate::statement::Kind;
use writfold_kb::gate::{GateVerb, Say};

const RUN: &str = "run-20261101T090000Z-a1b2c3";

fn gate(w: &World, verb: GateVerb, at: i64) -> TestResult<(String, u8)> {
    let mut request = w.request(Verb::Gate(verb));
    request.now = Some(at);
    w.run(&request)
}

fn status(w: &World) -> TestResult<(String, u8)> {
    let verb = GateVerb::Status {
        about: Vec::new(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    };
    gate(w, verb, NOW + 3600)
}

/// Rewrite a JSON record as an earlier release wrote it: without `field`,
/// with its digest recomputed when it carries one.
fn without(path: &std::path::Path, field: &str) -> TestResult {
    let mut value: serde_json::Value = serde_json::from_slice(&std::fs::read(path)?)?;
    let map = value.as_object_mut().ok_or("not an object")?;
    assert!(
        map.remove(field).is_some(),
        "{} has no {field}",
        path.display()
    );
    if map.remove("digest").is_some() {
        let canonical = writfold_kb::gate::receipt::canonical(&value);
        let hex: String = (Sha256::digest(canonical.as_bytes()).iter())
            .map(|b| format!("{b:02x}"))
            .collect();
        value["digest"] = serde_json::Value::String(format!("sha256:{hex}"));
    }
    std::fs::write(path, serde_json::to_vec_pretty(&value)?)?;
    Ok(())
}

fn files(dir: &std::path::Path) -> TestResult<Vec<std::path::PathBuf>> {
    let mut found: Vec<_> = std::fs::read_dir(dir)?
        .flatten()
        .map(|e| e.path())
        .collect();
    found.retain(|p| p.extension().is_some_and(|x| x == "json"));
    found.sort();
    Ok(found)
}

fn define(w: &World, id: &str, body: &str) -> TestResult {
    let gates = w.kb.join(".writfold/gates");
    std::fs::create_dir_all(&gates)?;
    let head = format!("schema = \"writfold-gate/1\"\nid = \"{id}\"\nversion = 1\n");
    std::fs::write(gates.join(format!("{id}.toml")), head + body)?;
    Ok(())
}

#[test]
fn a_gate_receipt_without_seq_is_invalid_and_counts_for_nothing() -> TestResult {
    let w = world(&[])?;
    define(
        &w,
        "ok",
        "class = \"mechanical\"\nargv = [\"true\"]\ntimeout_seconds = 30\nscope = [\"src/**\"]\n",
    )?;
    let run = GateVerb::Run {
        about: Vec::new(),
        id: "ok".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        record: None,
        base: None,
    };
    let (text, exit) = gate(&w, run, NOW)?;
    assert_eq!(exit, 0, "{text}");
    let receipts = files(&w.kb.join(format!("runs/{RUN}/gates")))?;
    let receipt = receipts.first().ok_or("no receipt")?;
    without(receipt, "seq")?;
    let (text, exit) = status(&w)?;
    assert!(
        text.contains("[invalid]") || text.contains("invalid="),
        "{text}"
    );
    assert!(!text.contains("gate ok [satisfied]"), "{text}");
    assert_ne!(exit, 0, "{text}");
    Ok(())
}

fn attest(w: &World, text: &str, at: i64) -> TestResult<(String, u8)> {
    let verb = GateVerb::Say(Say {
        about: Vec::new(),
        kind: Kind::Attested,
        id: "review".into(),
        text: text.into(),
        by: "owner".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    });
    gate(w, verb, at)
}

#[test]
fn a_statement_without_seq_is_invalid_and_the_earlier_one_stands() -> TestResult {
    let w = world(&[])?;
    define(&w, "review", "class = \"attested\"\nscope = [\"src/**\"]\n")?;
    attest(&w, "the first look", NOW)?;
    attest(&w, "the second look", NOW + 60)?;
    let dir = w.kb.join(format!("runs/{RUN}/statements"));
    let mut newest = None;
    for path in files(&dir)? {
        let value: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
        if value["seq"] == 2 {
            newest = Some(path);
        }
    }
    // The second statement, written as before `seq`, is not a statement:
    // the first one (seq 1) is the newest valid one and stands.
    without(&newest.ok_or("no second statement")?, "seq")?;
    let (text, exit) = status(&w)?;
    assert_ne!(exit, 0, "{text}");
    assert!(
        text.contains("[invalid] seq is missing or not a count") && text.contains("invalid=1"),
        "{text}"
    );
    assert!(
        text.contains("the first look") && !text.contains("the second look"),
        "{text}"
    );
    Ok(())
}

#[test]
fn a_decision_without_accepted_revision_reads_as_before() -> TestResult {
    let w = world(&[])?;
    let path =
        w.kb.join("proposals/decision/2026-03-02-batch-ledger-writes/proposal.md");
    let text = std::fs::read_to_string(&path)?;
    assert!(
        !text.contains("accepted_revision"),
        "the fixture decision carries the field"
    );
    let verb = Verb::Status {
        target: "proposal/decision/2026-03-02-batch-ledger-writes".into(),
    };
    let (shown, exit) = w.run(&w.request(verb))?;
    assert_eq!(exit, 0, "{shown}");
    assert!(shown.contains("[accepted]"), "{shown}");
    Ok(())
}
