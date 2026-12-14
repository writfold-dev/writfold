//! Exercise the guard on argv occurrences, not a map of winning values.
use super::harness::{Kb, Result, asset};
use super::{POSTGRES, VERSION, harbor};

const PROTECTED: &[&str] = &[
    "id",
    "kind",
    "name",
    "aliases",
    "owner",
    "lifecycle",
    "projects",
    "schema_version",
    "locator",
    "notes",
    "owner_source",
    "inspect",
    "created",
    "verified_at",
    "ttl",
    "writfold_catalog",
    "writfold_change",
];

#[test]
fn protected_keys_cannot_be_injected_even_if_declared_and_otherwise_omitted() -> Result {
    let kb = Kb::new("protected")?;
    let mut body = String::from("[field.custom]\ntype = \"boolean\"\n");
    for &key in PROTECTED {
        let ty = if key == "schema_version" {
            "integer"
        } else {
            "string"
        };
        body.push_str(&format!("[field.{key}]\ntype = \"{ty}\"\n"));
    }
    kb.kind("custom", &body)?;
    for &key in PROTECTED {
        let value = if key == "schema_version" {
            "integer=7"
        } else {
            "string=other"
        };
        let last = format!("--field={key}:{value}");
        let args = asset("custom", &["--field", "custom:boolean=true", &last]);
        kb.reject(&args, 3, &["protected", key])?;
    }
    kb.run(&asset("custom", &["--field=custom:boolean=true"]), 0)?;
    Ok(())
}

#[test]
fn neither_an_owner_override_nor_a_typo_is_discarded() -> Result {
    let kb = harbor("owner")?;
    for (key, extra) in [
        ("owner", "owner:string=other"),
        ("pg_Version", "pg_Version:integer=15"),
    ] {
        let args = asset(
            POSTGRES,
            &[
                "--owner",
                "team-harbor",
                "--field",
                VERSION,
                "--field",
                extra,
            ],
        );
        kb.reject(&args, 3, &[key])?;
    }
    // The guard must speak before a missing required owner does.
    let args = asset(
        POSTGRES,
        &["--field", VERSION, "--field=owner:string=other"],
    );
    kb.reject(&args, 3, &["owner", "protected"])?;
    Ok(())
}

#[test]
fn duplicates_are_never_last_wins_even_across_tags_and_positions() -> Result {
    let kb = harbor("duplicates")?;
    kb.kind(
        "database",
        "is_a = \"workload\"\n[field.extra]\ntype = \"string\"",
    )?;
    let mut adjacent = super::LEDGER.to_vec();
    adjacent.extend(["--field", "pg_version:integer=18", "--field", VERSION]);
    kb.reject(&adjacent, 3, &["duplicate", "pg_version"])?;
    for first in [VERSION, "pg_version:string=15", "pg_version:integer=18"] {
        let mut args = vec![
            "record", "--field", first, "asset", "sample", "--kind", POSTGRES,
        ];
        args.extend([
            "--name",
            "Sample",
            "--owner",
            "team-harbor",
            "--field=extra:string=ok",
            "--field",
            VERSION,
        ]);
        kb.reject(&args, 3, &["duplicate", "pg_version"])?;
    }
    // A duplicate at index zero precedes an undeclared key at index one.
    let args = asset(
        POSTGRES,
        &[
            "--field",
            VERSION,
            "--field=typo:string=bad",
            "--field",
            VERSION,
        ],
    );
    kb.reject(&args, 3, &["duplicate", "pg_version"])?;
    Ok(())
}
