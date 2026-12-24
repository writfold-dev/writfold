//! Gate premises (#326, `docs/rfcs/2026-12-02-premise-pins.md`, "Gate
//! premises: implementation amendment"): a gate may declare the KB records
//! its check is about (`premises = [...]`); `gate run` records the blob ID
//! of each, read before the command and again after it; a receipt decides
//! only while every premise is at its recorded revision. A premise that
//! does not resolve refuses the run and nothing runs; a premise edited
//! while the command runs makes the outcome unknown; a gate that declares
//! none writes the receipt it always wrote.
mod support;

use std::path::{Path, PathBuf};
use support::{NOW, TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;

const RUN: &str = "run-20261101T090000Z-a1b2c3";
const RECORD: &str = "ktlo/2026/hbr-101-slow-ledger-flush.md";

fn define(w: &World, id: &str, script: &str, extra: &str) -> TestResult {
    let gates = w.kb.join(".writfold/gates");
    std::fs::create_dir_all(&gates)?;
    let argv = serde_json::to_string(&["sh", "-c", script])?;
    let text = format!(
        "schema = \"writfold-gate/1\"\nid = \"{id}\"\nversion = 1\nclass = \"mechanical\"\nargv = {argv}\ntimeout_seconds = 60\nscope = [\"src/ledger.rs\"]\n{extra}"
    );
    std::fs::write(gates.join(format!("{id}.toml")), text)?;
    Ok(())
}

fn gate(w: &World, verb: GateVerb) -> TestResult<(String, u8)> {
    let mut request = w.request(Verb::Gate(verb));
    request.now = Some(NOW + 60);
    w.run(&request)
}

fn run(w: &World, id: &str) -> TestResult<(String, u8)> {
    gate(
        w,
        GateVerb::Run {
            about: Vec::new(),
            id: id.into(),
            run: Some(RUN.into()),
            repo: Some(w.code.clone()),
            record: None,
            base: None,
        },
    )
}

fn status(w: &World) -> TestResult<String> {
    let (text, _) = gate(
        w,
        GateVerb::Status {
            about: Vec::new(),
            run: Some(RUN.into()),
            repo: Some(w.code.clone()),
        },
    )?;
    Ok(text)
}

fn state_of(text: &str, id: &str) -> TestResult<String> {
    let prefix = format!("gate {id} [");
    let line =
        (text.lines().find(|l| l.starts_with(&prefix))).ok_or(format!("no {id}:\n{text}"))?;
    Ok(line[prefix.len()..]
        .split(']')
        .next()
        .unwrap_or_default()
        .to_owned())
}

fn receipts(w: &World, id: &str) -> TestResult<Vec<PathBuf>> {
    let dir = w.kb.join(format!("runs/{RUN}/gates"));
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut out: Vec<PathBuf> = (std::fs::read_dir(dir)?.flatten().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with(&format!("{id}-")))
        })
        .collect();
    out.sort();
    Ok(out)
}

/// The one receipt, or an error naming how many there are.
fn only(found: Vec<PathBuf>) -> TestResult<PathBuf> {
    match found.as_slice() {
        [one] => Ok(one.clone()),
        _ => Err(format!("{} receipts, want one", found.len()).into()),
    }
}

fn json(path: &Path) -> TestResult<serde_json::Value> {
    Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
}

fn append(w: &World, path: &str, text: &str) -> TestResult {
    let file = w.kb.join(path);
    let mut bytes = std::fs::read(&file)?;
    bytes.extend_from_slice(text.as_bytes());
    std::fs::write(file, bytes)?;
    Ok(())
}

#[test]
fn a_receipt_holds_while_its_premise_does_and_its_bytes_never_change() -> TestResult {
    let w = world(&[])?;
    define(&w, "flush", "true", "premises = [\"HBR-101\"]\n")?;
    let (text, exit) = run(&w, "flush")?;
    assert_eq!(exit, 0, "{text}");
    let path = only(receipts(&w, "flush")?)?;
    let blob = git(&w.kb, &["hash-object", RECORD])?;
    assert_eq!(
        json(&path)?["premises"],
        serde_json::json!([{"record": "HBR-101", "path": RECORD, "blob": blob.trim()}])
    );
    let text = status(&w)?;
    assert_eq!(state_of(&text, "flush")?, "satisfied", "{text}");
    assert!(text.contains("premise: HBR-101 [held]"), "{text}");
    let bytes = std::fs::read(&path)?;

    // Only the premise changes: the receipt reads stale and names it.
    append(&w, RECORD, "\nA later note.\n")?;
    let text = status(&w)?;
    assert_eq!(state_of(&text, "flush")?, "stale", "{text}");
    assert!(text.contains("HBR-101 [moved] recorded"), "{text}");
    assert!(
        text.contains("no longer holds: premise HBR-101 [moved]"),
        "{text}"
    );
    assert_eq!(
        std::fs::read(&path)?,
        bytes,
        "the receipt is never rewritten"
    );

    // Running it again rebinds: a new receipt, the old one kept as it was.
    let (text, exit) = run(&w, "flush")?;
    assert_eq!(exit, 0, "{text}");
    assert_eq!(receipts(&w, "flush")?.len(), 2);
    assert_eq!(state_of(&status(&w)?, "flush")?, "satisfied");
    assert_eq!(std::fs::read(&path)?, bytes);

    // A premise that no longer resolves is never held.
    std::fs::remove_file(w.kb.join(RECORD))?;
    let text = status(&w)?;
    assert_eq!(state_of(&text, "flush")?, "stale", "{text}");
    assert!(text.contains("HBR-101 [unresolved: missing]"), "{text}");
    Ok(())
}

#[test]
fn an_unresolved_premise_refuses_the_run_and_nothing_runs() -> TestResult {
    let w = world(&[])?;
    let marker = w.base.join("ran");
    let script = format!("touch {}", marker.display());
    define(&w, "flush", &script, "premises = [\"NOPE-1\"]\n")?;
    let refused = match run(&w, "flush") {
        Ok((text, exit)) => format!("exit {exit}: {text}"),
        Err(e) => format!("{e:?}"),
    };
    assert!(
        refused.contains("relies on NOPE-1, which does not resolve here (missing"),
        "{refused}"
    );
    assert!(!marker.exists(), "the command ran");
    assert!(receipts(&w, "flush")?.is_empty(), "a receipt was written");
    Ok(())
}

#[test]
fn a_premise_edited_while_the_command_runs_makes_it_unknown() -> TestResult {
    let w = world(&[])?;
    let script = format!("printf '\\nedited\\n' >> {}", w.kb.join(RECORD).display());
    define(&w, "flush", &script, "premises = [\"HBR-101\"]\n")?;
    let before = git(&w.kb, &["hash-object", RECORD])?;
    let (text, _) = run(&w, "flush")?;
    assert!(
        text.contains("premise HBR-101 changed while the command ran"),
        "{text}"
    );
    let path = only(receipts(&w, "flush")?)?;
    let value = json(&path)?;
    assert_eq!(value["result"]["outcome"], "unknown");
    assert_eq!(value["result"]["subject_moved"], true);
    assert_eq!(value["premises"][0]["blob"], before.trim());
    assert_eq!(state_of(&status(&w)?, "flush")?, "stale");
    Ok(())
}

#[test]
fn the_declared_set_is_part_of_the_definition() -> TestResult {
    let w = world(&[])?;
    define(&w, "flush", "true", "")?;
    let (text, exit) = run(&w, "flush")?;
    assert_eq!(exit, 0, "{text}");
    let plain = only(receipts(&w, "flush")?)?;
    assert!(
        json(&plain)?.get("premises").is_none(),
        "no key without premises"
    );
    assert_eq!(state_of(&status(&w)?, "flush")?, "satisfied");
    // Declaring a premise unbinds the earlier receipt.
    define(&w, "flush", "true", "premises = [\"HBR-101\"]\n")?;
    let text = status(&w)?;
    assert_eq!(state_of(&text, "flush")?, "stale", "{text}");
    assert!(text.contains("the definition changed"), "{text}");
    // The order it is written in is not part of it.
    let (text, exit) = run(&w, "flush")?;
    assert_eq!(exit, 0, "{text}");
    define(&w, "flush", "true", "premises = [ \"HBR-101\" ]\n")?;
    assert_eq!(state_of(&status(&w)?, "flush")?, "satisfied");
    Ok(())
}

#[test]
fn a_premise_key_is_checked_at_its_column() -> TestResult {
    let w = world(&[])?;
    for (extra, why) in [
        ("premises = []\n", "needs at least one record ID"),
        ("premises = [\"A-1\", \"A-1\"]\n", "names \"A-1\" twice"),
        ("premises = [\"a b\"]\n", "is not a record ID"),
    ] {
        define(&w, "flush", "true", extra)?;
        let text = status(&w)?;
        assert!(text.contains(why), "{extra}: {text}");
    }
    let gates = w.kb.join(".writfold/gates");
    std::fs::write(
        gates.join("flush.toml"),
        "schema = \"writfold-gate/1\"\nid = \"flush\"\nversion = 1\nclass = \"attested\"\nscope = [\"src/ledger.rs\"]\npremises = [\"HBR-101\"]\n",
    )?;
    let text = status(&w)?;
    assert!(text.contains("`premises` is for mechanical"), "{text}");
    Ok(())
}
