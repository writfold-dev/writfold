//! A lifecycle edge that needs gates (`[needs]`, #285) and a gate whose
//! subject is a KB record (`gate run NAME --record ID`, #295): the edge is
//! refused unless each named gate has a current receipt of the run about
//! this record in these bytes; a pass for another record, or for the same
//! record before it changed, is not one. The way past stays on the record,
//! and a clean change keeps the receipts it stood on, so `vocab check
//! --since` can tell it from a hand edit.
mod support;

use support::vocab::{put, put_asset, put_kind};
use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;
use writfold_kb::write::Write;
use writfold_kb::write::status::SetStatus;

const RUN: &str = "run-20261101T090000Z-a1b2c3";
const LIFE_PATH: &str = ".writfold/vocabulary/lifecycles/svc.toml";
const LIFE: &str = "schema = \"writfold-lifecycle/1\"\nlifecycle = \"svc\"\nstates = [\"planned\", \"active\", \"deprecated\", \"retired\"]\nedges = [\"planned -> active\", \"active -> deprecated\", \"deprecated -> retired\"]\npast = [\"active -> retired\"]\nfinal = [\"retired\"]\n\n[needs]\n\"deprecated -> retired\" = [\"gate:decommission\"]\n\"active->retired\" = [\"gate:decommission\"]\n";

fn declared() -> TestResult<World> {
    let w = world(&[])?;
    put(&w, LIFE_PATH, LIFE)?;
    put_kind(&w, "service", "lifecycle = \"svc\"\n")?;
    let gate = "schema = \"writfold-gate/1\"\nid = \"decommission\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"true\"]\ntimeout_seconds = 60\nscope = [\"src/ledger.rs\"]\n";
    put(&w, ".writfold/gates/decommission.toml", gate)?;
    put_asset(&w, "svc-1", "service", "deprecated")?;
    put_asset(&w, "svc-2", "service", "deprecated")?;
    Ok(w)
}

fn record_run(w: &World, id: &str, record: Option<&str>) -> TestResult<(String, u8)> {
    let verb = GateVerb::Run {
        about: Vec::new(),
        id: id.into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        record: record.map(str::to_owned),
        base: None,
    };
    let mut request = w.request(Verb::Gate(verb));
    request.now = Some(NOW);
    w.run(&request)
}

fn set(target: &str, word: &str, note: Option<&str>) -> Write {
    let (run, repo) = (Some(RUN.to_owned()), None);
    Write::SetStatus(SetStatus {
        target: target.into(),
        state: word.into(),
        note: note.map(str::to_owned),
        run,
        repo,
        ..SetStatus::default()
    })
}

fn request(w: &World, write: Write) -> writfold_kb::Request {
    let mut request = w.request(Verb::Write(write));
    request.cwd.clone_from(&w.code);
    request
}

fn change(w: &World, write: Write) -> TestResult<(String, u8)> {
    w.run(&request(w, write))
}

fn refused(w: &World, write: Write) -> TestResult<String> {
    match writfold_kb::run(&request(w, write)) {
        Err(error) if error.exit_code() == 3 => Ok(error.to_string()),
        Err(error) => Err(format!("expected a refusal, got {error}").into()),
        Ok(output) => Err(format!("expected a refusal, got\n{}", output.text).into()),
    }
}

fn file(w: &World, id: &str) -> TestResult<String> {
    Ok(std::fs::read_to_string(
        w.kb.join(format!("inventory/assets/{id}.json")),
    )?)
}

const NEEDS: &str = "refused: deprecated -> retired of svc-1 needs gate decommission passed for it: no receipt of this run is about it; next: writfold kb gate run decommission --record svc-1 --run run-20261101T090000Z-a1b2c3";

#[test]
fn the_edge_is_refused_without_a_receipt() -> TestResult {
    let w = declared()?;
    let before = file(&w, "svc-1")?;
    assert_eq!(refused(&w, set("svc-1", "retired", None))?, NEEDS);
    assert_eq!(file(&w, "svc-1")?, before);
    // A repository receipt of the same gate is not about the record.
    let (text, exit) = record_run(&w, "decommission", None)?;
    assert_eq!(exit, 0, "{text}");
    assert_eq!(refused(&w, set("svc-1", "retired", None))?, NEEDS);
    Ok(())
}

#[test]
fn a_pass_for_another_record_does_not_count() -> TestResult {
    let w = declared()?;
    let (text, exit) = record_run(&w, "decommission", Some("svc-2"))?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("record=svc-2@"), "{text}");
    assert_eq!(refused(&w, set("svc-1", "retired", None))?, NEEDS);
    // It is the receipt for svc-2 that moves svc-2.
    let (text, exit) = change(&w, set("svc-2", "retired", None))?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}

#[test]
fn a_pass_before_the_record_changed_does_not_count() -> TestResult {
    let w = declared()?;
    let (_, exit) = record_run(&w, "decommission", Some("svc-1"))?;
    assert_eq!(exit, 0);
    let text = file(&w, "svc-1")?.replace("\"name\": \"svc-1\"", "\"name\": \"svc-one\"");
    put(&w, "inventory/assets/svc-1.json", &text)?;
    assert_eq!(refused(&w, set("svc-1", "retired", None))?, NEEDS);
    // Run again for the new bytes and it goes through.
    let (_, exit) = record_run(&w, "decommission", Some("svc-1"))?;
    assert_eq!(exit, 0);
    assert_eq!(change(&w, set("svc-1", "retired", None))?.1, 0);
    Ok(())
}

#[test]
fn a_pass_over_other_content_in_scope_is_stale() -> TestResult {
    let w = declared()?;
    let (_, exit) = record_run(&w, "decommission", Some("svc-1"))?;
    assert_eq!(exit, 0);
    std::fs::write(w.code.join("src/ledger.rs"), "pub fn changed() {}\n")?;
    let said = refused(&w, set("svc-1", "retired", None))?;
    assert!(said.contains("its receipt is about other bytes"), "{said}");
    Ok(())
}

#[test]
fn a_current_receipt_allows_the_edge_and_stays_on_the_record() -> TestResult {
    let w = declared()?;
    let (text, exit) = record_run(&w, "decommission", Some("svc-1"))?;
    assert_eq!(exit, 0, "{text}");
    assert!(
        text.contains("gate decommission [pass] mechanical pass exit=0")
            && text.contains("record=svc-1@"),
        "{text}"
    );
    let (text, exit) = change(&w, set("svc-1", "retired", None))?;
    assert_eq!(exit, 0, "{text}");
    let record: serde_json::Value = serde_json::from_str(&file(&w, "svc-1")?)?;
    assert_eq!(record["lifecycle"], "retired");
    let kept = &record["writfold_change"];
    assert_eq!(
        (kept["from"].as_str(), kept["to"].as_str()),
        (Some("deprecated"), Some("retired"))
    );
    let receipts = kept["receipts"].as_array().cloned().unwrap_or_default();
    assert_eq!(receipts.len(), 1, "{kept}");
    let path = receipts[0].as_str().unwrap_or_default();
    assert!(
        path.starts_with(&format!("runs/{RUN}/gates/decommission-")),
        "{path}"
    );
    assert!(w.kb.join(path).is_file());
    assert!(
        kept.get("note").is_none(),
        "a clean change has no note: {kept}"
    );
    Ok(())
}

#[test]
fn the_receipt_names_its_record_and_a_repository_receipt_does_not() -> TestResult {
    let w = declared()?;
    record_run(&w, "decommission", None)?;
    record_run(&w, "decommission", Some("svc-1"))?;
    let dir = w.kb.join(format!("runs/{RUN}/gates"));
    let mut seen = (0, 0);
    for entry in std::fs::read_dir(dir)? {
        let value: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(entry?.path())?)?;
        match value["subject"].get("record") {
            None => seen.0 += 1,
            Some(record) => {
                seen.1 += 1;
                assert_eq!(record["id"], "svc-1");
                let digest = record["digest"].as_str().unwrap_or_default();
                assert!(
                    digest.starts_with("sha256:") && digest.len() == 71,
                    "{digest}"
                );
            }
        }
        assert_eq!(value["schema"], "writfold-gate-receipt/1");
    }
    assert_eq!(seen, (1, 1));
    // `gate lines` shows the record subject and never counts it as the repository's.
    let mut request = w.request(Verb::Gate(GateVerb::Lines {
        about: Vec::new(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    }));
    request.now = Some(NOW);
    let (lines, _) = w.run(&request)?;
    assert!(
        lines.contains("decommission: pass exit=0 for record svc-1@"),
        "{lines}"
    );
    Ok(())
}

#[test]
fn a_past_edge_with_a_note_goes_on_the_record_without_receipts() -> TestResult {
    let w = declared()?;
    put_asset(&w, "svc-3", "service", "active")?;
    let said = refused(&w, set("svc-3", "retired", None))?;
    assert!(
        said.contains("is taken only on the record: add --note TEXT"),
        "{said}"
    );
    let (text, exit) = change(&w, set("svc-3", "retired", Some("the vendor shut it down")))?;
    assert_eq!(exit, 0, "{text}");
    // The key was written `active->retired`; it is matched by its edge.
    assert!(
        text.contains("is matched by its edge, active -> retired"),
        "{text}"
    );
    let record: serde_json::Value = serde_json::from_str(&file(&w, "svc-3")?)?;
    assert_eq!(record["writfold_change"]["note"], "the vendor shut it down");
    assert_eq!(record["writfold_change"]["receipts"], serde_json::json!([]));
    Ok(())
}

#[test]
fn a_note_is_no_way_past_a_clean_only_edge() -> TestResult {
    let w = declared()?;
    let said = refused(&w, set("svc-1", "retired", Some("just do it")))?;
    assert!(
        said.contains("needs gate decommission passed for it")
            && said.contains("a note is not a way past a clean change"),
        "{said}"
    );
    Ok(())
}

#[test]
fn since_flags_a_hand_edit_across_a_gated_edge() -> TestResult {
    let w = declared()?;
    let rev = support::git(&w.kb, &["rev-parse", "HEAD"])?
        .trim()
        .to_owned();
    record_run(&w, "decommission", Some("svc-1"))?;
    assert_eq!(change(&w, set("svc-1", "retired", None))?.1, 0);
    let by_hand = file(&w, "svc-2")?.replace("deprecated", "retired");
    std::fs::write(w.kb.join("inventory/assets/svc-2.json"), by_hand)?;
    let (text, _) = w.run(&w.request(Verb::VocabSince { since: rev }))?;
    let row = |id: &str| {
        let at = format!("asset {id} ");
        text.lines()
            .filter(|l| l.contains(&at))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(row("svc-2").contains("vocab=off-table"), "{text}");
    assert!(!row("svc-1").contains("off-table"), "{text}");
    assert!(
        text.contains("needs gates for it, and the record holds no receipts it stood on"),
        "{text}"
    );
    Ok(())
}
