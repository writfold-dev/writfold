//! Guardrails over the ontology (#317, #318, #322): `find --where --expect`
//! as a gate's verdict, `@record` from the run's record subject, the lint
//! of `[needs]` gates and of a query gate, `gate verify` of a receipt about
//! a record, and `vocab check --since` over a hand-written receipts list.
mod support;

use serde_json::{Value, json};
use support::vocab::{put, put_asset, put_kind};
use support::{NOW, TestResult, World, git, world};
use writfold_kb::gate::GateVerb;
use writfold_kb::write::Write;
use writfold_kb::write::status::SetStatus;
use writfold_kb::{Expect, Verb};

const RUN: &str = "run-20261101T090000Z-a1b2c3";
const LIFE_PATH: &str = ".writfold/vocabulary/lifecycles/svc.toml";
const LIFE: &str = "schema = \"writfold-lifecycle/1\"\nlifecycle = \"svc\"\nstates = [\"planned\", \"active\", \"deprecated\", \"retired\"]\nedges = [\"planned -> active\", \"active -> deprecated\", \"deprecated -> retired\"]\nfinal = [\"retired\"]\n\n[needs]\n\"deprecated -> retired\" = [\"gate:decommission\"]\n";

fn gate(id: &str, argv: &str) -> String {
    format!(
        "schema = \"writfold-gate/1\"\nid = \"{id}\"\nversion = 1\nclass = \"mechanical\"\nargv = {argv}\ntimeout_seconds = 60\nscope = [\"src/ledger.rs\"]\ncalled_by = \"person\"\n"
    )
}

/// Two services, one of them depending on a database, in a vocabulary
/// with a lifecycle that needs a gate that reads its record.
fn declared() -> TestResult<World> {
    let w = world(&[])?;
    for dir in ["inventory/assets", "inventory/relationships"] {
        for entry in std::fs::read_dir(w.kb.join(dir))? {
            std::fs::remove_file(entry?.path())?;
        }
    }
    put(&w, LIFE_PATH, LIFE)?;
    put_kind(&w, "service", "lifecycle = \"svc\"\n")?;
    put_kind(&w, "database", "")?;
    let reads = "[\"sh\", \"-c\", \"test \\\"$WRITFOLD_RECORD\\\" = svc-1\"]";
    put(
        &w,
        ".writfold/gates/decommission.toml",
        &gate("decommission", reads),
    )?;
    put_asset(&w, "svc-1", "service", "deprecated")?;
    put_asset(&w, "svc-2", "service", "deprecated")?;
    put_asset(&w, "db-1", "database", "active")?;
    support::vocab::link(&w, "depends-on", "svc-1", "db-1")?;
    Ok(w)
}

fn find(w: &World, expr: &str, expect: Option<Expect>) -> TestResult<(String, u8)> {
    let mut request = w.request(Verb::FindWhere {
        expr: expr.into(),
        want: expect,
    });
    request.json = true;
    request.budget = writfold_kb::MAX_BUDGET;
    w.run(&request)
}

fn trailer(text: &str) -> TestResult<Value> {
    Ok(serde_json::from_str::<Value>(text)?["trailer"].clone())
}

#[test]
fn none_holds_only_over_a_whole_scan_with_no_row() -> TestResult {
    let w = declared()?;
    let (text, exit) = find(&w, "is:service kind:database", Some(Expect::None))?;
    assert_eq!(
        (trailer(&text)?["expect"].as_str(), exit),
        (Some("holds"), 0),
        "{text}"
    );
    // A row is a witness: the expectation is violated and the rows say which.
    let (text, exit) = find(&w, "is:service", Some(Expect::None))?;
    let body: Value = serde_json::from_str(&text)?;
    assert_eq!(body["trailer"]["expect"], "violated", "{text}");
    assert_eq!(body["rows"].as_array().map(Vec::len), Some(2), "{text}");
    assert_eq!(exit, 2);
    // Without the flag the same query exits 0: the verdict is the kernel's.
    let (_, exit) = find(&w, "is:service", None)?;
    assert_eq!(exit, 0);
    Ok(())
}

#[test]
fn some_holds_on_a_witness_and_is_violated_by_a_whole_empty_scan() -> TestResult {
    let w = declared()?;
    let (text, exit) = find(&w, "is:database", Some(Expect::Some))?;
    assert_eq!(
        (trailer(&text)?["expect"].as_str(), exit),
        (Some("holds"), 0),
        "{text}"
    );
    let (text, exit) = find(&w, "is:service kind:database", Some(Expect::Some))?;
    assert_eq!(
        (trailer(&text)?["expect"].as_str(), exit),
        (Some("violated"), 2),
        "{text}"
    );
    Ok(())
}

#[test]
fn a_file_that_did_not_read_makes_none_unknown_and_never_holds() -> TestResult {
    let w = declared()?;
    put(&w, "inventory/assets/torn.json", "{ \"id\": \"torn\", \n")?;
    let (text, exit) = find(&w, "is:service kind:database", Some(Expect::None))?;
    let t = trailer(&text)?;
    assert_eq!(t["expect"], "unknown", "{text}");
    assert_eq!(exit, 2);
    // A witness still refutes `none`, whatever else is unread ...
    let (text, exit) = find(&w, "is:service", Some(Expect::None))?;
    assert_eq!(
        (trailer(&text)?["expect"].as_str(), exit),
        (Some("violated"), 2)
    );
    // ... and still meets `some`, in any universe.
    let (text, exit) = find(&w, "is:service", Some(Expect::Some))?;
    assert_eq!(
        (trailer(&text)?["expect"].as_str(), exit),
        (Some("holds"), 0),
        "{text}"
    );
    // But an empty partial scan does not violate `some`: it is not told.
    let (text, exit) = find(&w, "is:service kind:database", Some(Expect::Some))?;
    assert_eq!(
        (trailer(&text)?["expect"].as_str(), exit),
        (Some("unknown"), 2),
        "{text}"
    );
    Ok(())
}

#[test]
fn record_is_a_usage_error_outside_a_gate_run() -> TestResult {
    let w = declared()?;
    let request = w.request(Verb::FindWhere {
        expr: "out:depends-on=@record".into(),
        want: Some(Expect::None),
    });
    let said = writfold_kb::run(&request).err().map(|e| e.to_string());
    assert!(said.is_some_and(|s| s.contains("`@record` needs a record") && s.contains("column 5")),);
    Ok(())
}

fn gate_run(w: &World, id: &str, record: Option<&str>) -> TestResult<(String, u8)> {
    let verb = GateVerb::Run {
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

#[test]
fn the_command_finds_the_run_s_record_in_its_environment() -> TestResult {
    let w = declared()?;
    let (text, exit) = gate_run(&w, "decommission", Some("svc-1"))?;
    assert_eq!(exit, 0, "{text}");
    // The same gate for another record, and for none, fails: the variable
    // is set for a record run and for nothing else.
    let (text, exit) = gate_run(&w, "decommission", Some("svc-2"))?;
    assert_eq!(exit, 2, "{text}");
    let (text, exit) = gate_run(&w, "decommission", None)?;
    assert_eq!(exit, 2, "{text}");
    Ok(())
}

fn lint(w: &World, deny: bool) -> TestResult<(Vec<(String, String)>, u8)> {
    let verb = Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: deny,
        records: false,
        rename: None,
    };
    let output = writfold_kb::run(&w.request(verb))?;
    let report = output.shown.unwrap_or_default();
    let found = report
        .diagnostics
        .iter()
        .map(|d| (d.code.to_owned(), d.message.clone()))
        .collect();
    Ok((found, output.exit))
}

#[test]
fn a_needs_gate_with_no_definition_is_an_error_with_a_suggestion() -> TestResult {
    let w = declared()?;
    let typo = LIFE.replace("gate:decommission", "gate:decomission");
    put(&w, LIFE_PATH, &typo)?;
    let (found, exit) = lint(&w, false)?;
    assert_eq!(exit, 2, "{found:?}");
    assert!(
        found.iter().any(|(c, m)| c == "ref.undefined"
            && m.contains("lifecycle `svc` owes gate `decomission`, which is not defined")),
        "{found:?}"
    );
    let output = writfold_kb::run(&w.request(Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: false,
        rename: None,
    }))?;
    let drawn = output
        .shown
        .map(|r| {
            r.diagnostics
                .iter()
                .filter_map(|d| d.help.clone())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    assert!(
        drawn
            .iter()
            .any(|h| h.contains("did you mean `decommission`?")),
        "{drawn:?}"
    );
    Ok(())
}

#[test]
fn a_gate_that_never_sees_its_record_is_a_warning() -> TestResult {
    let w = declared()?;
    // The shipped fixture gate reads the variable: clean.
    let (found, exit) = lint(&w, true)?;
    assert_eq!((found.as_slice(), exit), (&[][..], 0), "{found:?}");
    put(
        &w,
        ".writfold/gates/decommission.toml",
        &gate("decommission", "[\"true\"]"),
    )?;
    let (found, exit) = lint(&w, false)?;
    assert_eq!(exit, 0, "a warning alone does not fail: {found:?}");
    let said: Vec<&str> = found.iter().map(|(_, m)| m.as_str()).collect();
    assert!(
        said.iter()
            .any(|m| m.contains("gate `decommission` never sees the record")),
        "{said:?}"
    );
    let (_, exit) = lint(&w, true)?;
    assert_eq!(exit, 2, "--deny-warnings fails on it");
    // `@record` in the argv is seeing it.
    let argv = "[\"sh\", \"-c\", \"exit 0\", \"--where\", \"in:depends-on=@record\"]";
    put(
        &w,
        ".writfold/gates/decommission.toml",
        &gate("decommission", argv),
    )?;
    let (found, exit) = lint(&w, true)?;
    assert_eq!((found.as_slice(), exit), (&[][..], 0), "{found:?}");
    Ok(())
}

#[test]
fn a_query_gate_naming_what_nothing_declares_is_an_error_at_its_line() -> TestResult {
    let w = declared()?;
    let argv =
        "[\"writfold\", \"kb\", \"find\", \"--where\", \"is:servcie\", \"--expect\", \"none\"]";
    put(&w, ".writfold/gates/typo.toml", &gate("typo", argv))?;
    let output = writfold_kb::run(&w.request(Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: false,
        rename: None,
    }))?;
    let report = output.shown.unwrap_or_default();
    let found = report
        .diagnostics
        .iter()
        .find(|d| d.code == "ref.undefined" && d.file.ends_with("gates/typo.toml"))
        .ok_or("no diagnostic for the query")?;
    assert!(
        found.message.contains("kind \"servcie\" is not declared"),
        "{}",
        found.message
    );
    let at = found.at.ok_or("no position")?;
    let text = std::fs::read_to_string(w.kb.join(".writfold/gates/typo.toml"))?;
    let line = text.lines().nth(at.line as usize - 1).unwrap_or_default();
    assert!(
        line.starts_with("argv = ") && at.len > 0 && line.contains("is:servcie"),
        "{line}"
    );
    assert_eq!(output.exit, 2);
    // An expression that is not one is `value.form`.
    let bad = argv.replace("is:servcie", "is database");
    put(&w, ".writfold/gates/typo.toml", &gate("typo", &bad))?;
    let (found, _) = lint(&w, false)?;
    assert!(found.iter().any(|(c, _)| c == "value.form"), "{found:?}");
    Ok(())
}

fn set(target: &str) -> Write {
    Write::SetStatus(SetStatus {
        target: target.into(),
        state: "retired".into(),
        run: Some(RUN.to_owned()),
        ..SetStatus::default()
    })
}

fn receipt_of(w: &World, gate: &str, record: &str) -> TestResult<String> {
    let dir = w.kb.join(format!("runs/{RUN}/gates"));
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let value: Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
        if value["gate"] == gate && value["subject"]["record"]["id"] == record {
            found.push(path);
        }
    }
    found.sort();
    let path = found.pop().ok_or("no receipt")?;
    Ok(path.strip_prefix(&w.kb)?.display().to_string())
}

fn verify(w: &World, receipt: &str) -> TestResult<String> {
    let mut request = w.request(Verb::Gate(GateVerb::Verify {
        receipt: receipt.into(),
        repo: Some(w.code.clone()),
    }));
    request.now = Some(NOW);
    Ok(w.run(&request)?.0)
}

#[test]
fn verify_reruns_a_record_receipt_for_the_same_record_and_its_bytes() -> TestResult {
    let w = declared()?;
    git(&w.code, &["rev-parse", "HEAD"])?;
    let (text, exit) = gate_run(&w, "decommission", Some("svc-1"))?;
    assert_eq!(exit, 0, "{text}");
    let receipt = receipt_of(&w, "decommission", "svc-1")?;
    // The command reads $WRITFOLD_RECORD: it agrees only when re-run for svc-1.
    let said = verify(&w, &receipt)?;
    assert!(said.contains("[agree]"), "{said}");
    // The record moved since: the re-run is about other bytes.
    let moved = std::fs::read_to_string(w.kb.join("inventory/assets/svc-1.json"))?
        .replace("\"name\": \"svc-1\"", "\"name\": \"svc-one\"");
    put(&w, "inventory/assets/svc-1.json", &moved)?;
    let said = verify(&w, &receipt)?;
    assert!(
        said.contains("[inconclusive]") && said.contains("is about other bytes"),
        "{said}"
    );
    Ok(())
}

fn by_hand(w: &World, id: &str, receipts: Value) -> TestResult {
    let path = format!("inventory/assets/{id}.json");
    let mut record: Value = serde_json::from_str(&std::fs::read_to_string(w.kb.join(&path))?)?;
    record["lifecycle"] = json!("retired");
    record["writfold_change"] =
        json!({"from": "deprecated", "to": "retired", "receipts": receipts});
    put(w, &path, &format!("{record}\n"))
}

fn since(w: &World, rev: &str) -> TestResult<String> {
    Ok(w.run(&w.request(Verb::VocabSince { since: rev.into() }))?.0)
}

#[test]
fn a_receipts_list_must_stand_on_receipts_for_the_record() -> TestResult {
    let w = declared()?;
    let rev = git(&w.kb, &["rev-parse", "HEAD"])?.trim().to_owned();
    gate_run(&w, "decommission", Some("svc-1"))?;
    gate_run(&w, "decommission", Some("svc-2"))?;
    let other = receipt_of(&w, "decommission", "svc-2")?;
    let mine = receipt_of(&w, "decommission", "svc-1")?;
    // Receipts that do not exist.
    by_hand(&w, "svc-2", json!(["runs/x/gates/decommission-fake.json"]))?;
    let text = since(&w, &rev)?;
    assert!(
        text.contains("vocab=off-table") && text.contains("no listed receipt passed for svc-2"),
        "{text}"
    );
    // A receipt that exists but is about another record.
    by_hand(&w, "svc-1", json!([other]))?;
    let text = since(&w, &rev)?;
    assert!(
        text.contains("no listed receipt passed for svc-1"),
        "{text}"
    );
    // The record's own receipt stands behind its change.
    by_hand(&w, "svc-1", json!([mine]))?;
    let text = since(&w, &rev)?;
    assert!(
        !text.contains("no listed receipt passed for svc-1"),
        "{text}"
    );
    assert!(
        !text
            .lines()
            .any(|l| l.contains("asset svc-1 ") && l.contains("off-table")),
        "{text}"
    );
    // The change `status --set` writes keeps the receipt it stood on, and is
    // not flagged by this check either.
    let w = declared()?;
    let rev = git(&w.kb, &["rev-parse", "HEAD"])?.trim().to_owned();
    gate_run(&w, "decommission", Some("svc-1"))?;
    let mut request = w.request(Verb::Write(set("svc-1")));
    request.cwd.clone_from(&w.code);
    w.run(&request)?;
    let text = since(&w, &rev)?;
    assert!(!text.contains("no listed receipt passed"), "{text}");
    assert!(!text.contains("vocab=off-table"), "{text}");
    Ok(())
}
