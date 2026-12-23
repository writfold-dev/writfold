//! Typed asset creation (#419), end to end through the ordinary writer.
#[path = "kb_asset_fields/arguments.rs"]
mod arguments;
#[path = "kb_asset_fields/guard.rs"]
mod guard;
#[path = "kb_asset_fields/harness.rs"]
mod harness;
mod own_home;
#[path = "kb_asset_fields/vocabulary.rs"]
mod vocabulary;

use harness::{Kb, Result, asset, named_asset};
use serde_json::Value;

const POSTGRES: &str = "postgres-database";
const VERSION: &str = "pg_version:integer=15";
const LEDGER: &[&str] = &[
    "record",
    "asset",
    "harbor-ledger",
    "--kind",
    POSTGRES,
    "--name",
    "Harbor ledger",
    "--owner",
    "team-harbor",
    "--lifecycle",
    "active",
];

fn harbor(case: &str) -> Result<Kb> {
    let kb = Kb::new(case)?;
    kb.kind("org/team", "")?;
    kb.kind(
        "workload",
        "required = [\"owner\"]\nlifecycle = \"workload\"",
    )?;
    kb.kind("database", "is_a = \"workload\"")?;
    kb.kind(
        POSTGRES,
        r#"is_a = "database"
required = ["pg_version"]
[field.pg_version]
type = "integer"
minimum = 12
maximum = 17"#,
    )?;
    kb.declare(
        "lifecycles/workload.toml",
        r#"schema = "writfold-lifecycle/1"
lifecycle = "workload"
states = ["planned", "active", "retired"]
edges = ["planned -> active", "active -> retired"]
final = ["retired"]
"#,
    )?;
    kb.declare(
        "relations/owned-by.toml",
        r#"schema = "writfold-relation/1"
relation = "owned-by"
description = "Accountable team"
from = ["workload"]
to = ["org/team"]
each_from = "one"
"#,
    )?;
    Ok(kb)
}

fn declarations(kb: &Kb) -> Result<(Value, String)> {
    let doc: Value = serde_json::from_str(&kb.run(&["vocab", "--json"], 0)?)?;
    let vocabulary = &doc["vocabulary"];
    assert_eq!(vocabulary["whole"], true);
    let cite = kb.run(
        &[
            "cite",
            "make",
            "--kind",
            "vocab",
            "id=kind:postgres-database#field:pg_version",
        ],
        0,
    )?;
    let pin = cite
        .split_whitespace()
        .find_map(|s| s.strip_prefix("def="))
        .ok_or("no field pin")?;
    Ok((vocabulary.clone(), pin.to_owned()))
}

fn conforms(kb: &Kb) -> Result {
    let check = kb.run(&["vocab", "check"], 0)?;
    assert!(check.contains("vocabulary=conforms"), "{check}");
    let found = kb.run(
        &[
            "find",
            "--where",
            "is:database pg_version<=15 out:owned-by=team-harbor",
            "--expect",
            "some",
        ],
        0,
    )?;
    assert!(found.contains("harbor-ledger"), "{found}");
    Ok(())
}

#[test]
fn ordinary_asset_create_is_not_a_link_or_a_certificate() -> Result {
    let mut kb = harbor("linked")?;
    let before = declarations(&kb)?;
    kb.run(&named_asset("team-harbor", "org/team", &[]), 0)?;
    let mut args = LEDGER.to_vec();
    args.extend(["--field", VERSION, "--json"]);
    let result: Value = serde_json::from_str(&kb.run(&args, 0)?)?;
    assert_eq!(result["verb"], "record-asset");
    assert_eq!(result["rows"][0]["kind"], "asset");
    assert_eq!(result["rows"][0]["id"], "harbor-ledger");
    assert_eq!(
        result["rows"][0]["path"],
        "inventory/assets/harbor-ledger.json"
    );
    assert_eq!(
        kb.read("harbor-ledger")?,
        r#"{
  "id": "harbor-ledger",
  "kind": "postgres-database",
  "name": "Harbor ledger",
  "owner": "team-harbor",
  "lifecycle": "active",
  "schema_version": 1,
  "pg_version": 15
}
"#
    );
    let missing = kb.run(&["vocab", "check"], 2)?;
    assert!(missing.contains("owned-by"), "{missing}");
    kb.run(
        &["record", "link", "owned-by", "harbor-ledger", "team-harbor"],
        0,
    )?;
    conforms(&kb)?;
    assert_eq!(declarations(&kb)?, before);
    kb.run(&["index", "rebuild"], 0)?;
    conforms(&kb)?;
    kb.switch_to_clean_clone()?;
    conforms(&kb)?;
    assert_eq!(declarations(&kb)?, before);
    Ok(())
}

#[test]
fn extra_fields_do_not_bypass_required_keys_types_ranges_or_states() -> Result {
    let kb = harbor("admission")?;
    kb.reject(LEDGER, 3, &["pg_version", "kinds/postgres-database.toml:2"])?;
    for field in [
        "pg_version:string=15",
        "pg_version:boolean=true",
        "pg_version:integer=11",
        "pg_version:integer=18",
    ] {
        let mut args = LEDGER.to_vec();
        args.extend(["--field", field]);
        kb.reject(&args, 3, &["pg_version", "kinds/postgres-database.toml:6"])?;
    }
    kb.reject(
        &asset(POSTGRES, &["--field", VERSION]),
        3,
        &["owner", "kinds/workload.toml:2"],
    )?;
    let bad_state = [
        "--owner",
        "team-harbor",
        "--lifecycle",
        "bogus",
        "--field",
        VERSION,
    ];
    kb.reject(
        &asset(POSTGRES, &bad_state),
        3,
        &["bogus", "lifecycles/workload.toml:"],
    )?;
    for (id, n) in [("lower", 12), ("upper", 17)] {
        let field = format!("pg_version:integer={n}");
        let options = ["--owner", "team-harbor", "--field", &field];
        kb.run(&named_asset(id, POSTGRES, &options), 0)?;
        let saved: Value = serde_json::from_str(&kb.read(id)?)?;
        assert_eq!(saved["pg_version"], n);
        assert_eq!(saved["lifecycle"], "planned");
    }
    Ok(())
}

#[test]
fn an_existing_id_or_alias_still_blocks_create() -> Result {
    let kb = harbor("fresh")?;
    kb.run(&asset("org/team", &["--aliases", "harbor-ledger"]), 0)?;
    for id in ["sample", "harbor-ledger"] {
        let options = ["--owner", "sample", "--field", VERSION];
        kb.reject(
            &named_asset(id, POSTGRES, &options),
            3,
            &["write conflict", id],
        )?;
    }
    Ok(())
}

#[test]
fn without_fields_or_vocabulary_the_ordinary_writer_keeps_its_layout() -> Result {
    let kb = Kb::new("ordinary")?;
    let ordinary = [
        "--owner",
        "team",
        "--locator",
        "local:demo",
        "--notes",
        "plain",
    ];
    kb.run(&asset("custom", &ordinary), 0)?;
    assert_eq!(
        kb.read("sample")?,
        r#"{
  "id": "sample",
  "kind": "custom",
  "name": "Sample",
  "owner": "team",
  "lifecycle": "active",
  "schema_version": 1,
  "locator": "local:demo",
  "notes": "plain"
}
"#
    );
    Ok(())
}
