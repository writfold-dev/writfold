//! Record path identity, canonical relationship filenames, bounded doubt,
//! case-only ID collisions, and `kb lint --records --rename [--write]` (#1757).
mod support;

use serde_json::Value;
use std::fs;
use support::vocab::{put, put_asset, put_kind, put_relation, verb};
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::write::Write;
use writfold_kb::write::record::Link;
use writfold_records::layout::{canonical_link_filename, parse_link_filename};

fn empty_kb() -> TestResult<World> {
    let w = world(&[])?;
    for dir in ["inventory/assets", "inventory/relationships"] {
        for entry in fs::read_dir(w.kb.join(dir))? {
            fs::remove_file(entry?.path())?;
        }
    }
    Ok(w)
}

fn find_json(w: &World, expr: &str) -> TestResult<(Value, u8)> {
    let mut req = w.request(Verb::FindWhere {
        expr: expr.into(),
        want: None,
    });
    req.json = true;
    req.budget = writfold_kb::MAX_BUDGET;
    let out = writfold_kb::run(&req)?;
    Ok((serde_json::from_str(&out.text)?, out.exit))
}

fn row_ids(body: &Value) -> Vec<String> {
    body["rows"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|r| r["id"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn canonical_link_names_round_trip_and_record_link_writes_them() -> TestResult {
    let cases = [
        (
            "depends-on",
            "harbor-api",
            "harbor-db",
            "depends-on__harbor-api__harbor-db.json",
        ),
        (
            "concerns",
            "HBR-101",
            "inv:2026/x",
            "concerns__HBR-101__inv%3A2026%2Fx.json",
        ),
        (
            "infra/uses",
            "proposal/decision/keep_it",
            "a__b",
            "infra%2Fuses__proposal%2Fdecision%2Fkeep_it__a%5F%5Fb.json",
        ),
        (
            ".hidden",
            "_lead",
            "trail_",
            "%2Ehidden__%5Flead__trail%5F.json",
        ),
        ("pct%rel", "a%2Fb", "c:d", "pct%25rel__a%252Fb__c%3Ad.json"),
    ];
    for (ty, from, to, want) in cases {
        let got = canonical_link_filename(ty, from, to).ok_or("canonical name")?;
        assert_eq!(got, want, "encode ({ty}, {from}, {to})");
        let parsed = parse_link_filename(&got).ok_or("parse canonical name")?;
        assert_eq!(parsed, (ty.to_owned(), from.to_owned(), to.to_owned()));
    }
    let w = empty_kb()?;
    put_kind(&w, "service", "")?;
    put(
        &w,
        ".writfold/vocabulary/relations/infra/uses.toml",
        &support::vocab::relation("uses", ""),
    )?;
    put_asset(&w, "svc-a", "service", "active")?;
    put_asset(&w, "svc-b", "service", "active")?;
    let link = Link {
        rel: "infra/uses".into(),
        from: "svc-a".into(),
        to: "svc-b".into(),
        ..Link::default()
    };
    let (_, exit) = verb(&w, Verb::Write(Write::Link(link)))?;
    assert_eq!(exit, 0);
    assert!(
        w.kb.join("inventory/relationships/infra%2Fuses__svc-a__svc-b.json")
            .exists()
    );
    Ok(())
}

#[test]
fn unread_canonical_relationship_bounds_doubt_to_its_triple() -> TestResult {
    let w = empty_kb()?;
    put_kind(&w, "service", "")?;
    put_kind(&w, "database", "")?;
    put_relation(&w, "depends-on", "")?;
    for id in ["svc-1", "svc-2", "svc-3"] {
        put_asset(&w, id, "service", "active")?;
    }
    for id in ["db-1", "db-2", "db-3"] {
        put_asset(&w, id, "database", "active")?;
    }
    // Break one canonical database->database relationship file.
    put(
        &w,
        "inventory/relationships/depends-on__db-1__db-2.json",
        "{ not json\n",
    )?;
    // Every service stays told on !out:depends-on despite the broken db file.
    let (body, exit) = find_json(&w, "is:service !out:depends-on")?;
    assert_eq!(row_ids(&body), ["svc-1", "svc-2", "svc-3"]);
    assert_eq!(body["trailer"]["counts"]["undecided"], 0);
    assert_eq!(body["trailer"]["coverage"], "partial");
    assert_eq!(body["trailer"]["unreadable"], 1);
    assert_eq!(exit, 2);
    // Among databases, only db-1 is undecided; db-2 and db-3 stay told.
    let (body, exit) = find_json(&w, "is:database !out:depends-on")?;
    assert_eq!(row_ids(&body), ["db-2", "db-3"]);
    assert_eq!(body["trailer"]["counts"]["undecided"], 1);
    assert_eq!(exit, 2);
    // For !in:depends-on, only db-2 (the `to` end) is undecided.
    let (body, exit) = find_json(&w, "is:database !in:depends-on")?;
    assert_eq!(row_ids(&body), ["db-1", "db-3"]);
    assert_eq!(body["trailer"]["counts"]["undecided"], 1);
    assert_eq!(exit, 2);
    // An unread asset file does not cloud links between read IDs,
    // but puts alias-named ends in doubt.
    fs::remove_file(w.kb.join("inventory/relationships/depends-on__db-1__db-2.json"))?;
    put(&w, "inventory/assets/svc-broken.json", "{ broken\n")?;
    let (body, _) = find_json(&w, "is:database !out:depends-on")?;
    assert_eq!(row_ids(&body), ["db-1", "db-2", "db-3"]);
    assert_eq!(body["trailer"]["counts"]["undecided"], 0);
    // A link naming an alias becomes untold while an asset file is unread.
    put(
        &w,
        "inventory/relationships/depends-on__some-alias__db-2.json",
        "{\"type\": \"depends-on\", \"from\": \"some-alias\", \"to\": \"db-2\"}\n",
    )?;
    let (body, exit) = find_json(&w, "is:database !out:depends-on")?;
    assert_eq!(row_ids(&body), Vec::<String>::new());
    assert_eq!(body["trailer"]["counts"]["undecided"], 3);
    assert_eq!(exit, 2);
    Ok(())
}

fn lint_diags(w: &World) -> TestResult<(u8, Vec<writfold_sources::diag::Diagnostic>)> {
    let lint = writfold_kb::run(&w.request(Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: true,
        rename: None,
    }))?;
    let diags = lint
        .shown
        .iter()
        .flat_map(|r| r.diagnostics.iter().cloned())
        .collect();
    Ok((lint.exit, diags))
}

#[test]
fn misnamed_records_lint_and_rename_without_overwriting() -> TestResult {
    let w = empty_kb()?;
    put_kind(&w, "service", "")?;
    put(
        &w,
        "inventory/assets/wrong-name.json",
        "{\"id\": \"right-name\", \"kind\": \"service\", \"name\": \"Right\"}\n",
    )?;
    put(
        &w,
        "inventory/relationships/whatever.json",
        "{\"type\": \"depends-on\", \"from\": \"right-name\", \"to\": \"other\"}\n",
    )?;
    let (before_find, _) = find_json(&w, "is:service")?;
    assert_eq!(row_ids(&before_find), Vec::<String>::new());
    let (lint_exit, diags) = lint_diags(&w)?;
    assert_eq!(lint_exit, 2);
    let mv_a = "git mv inventory/assets/wrong-name.json inventory/assets/right-name.json";
    let mv_r = "git mv inventory/relationships/whatever.json inventory/relationships/depends-on__right-name__other.json";
    assert!(
        diags.iter().any(|d| d.help.as_deref() == Some(mv_a)),
        "{diags:#?}"
    );
    assert!(
        diags.iter().any(|d| d.help.as_deref() == Some(mv_r)),
        "{diags:#?}"
    );
    let rename = |write| {
        verb(
            &w,
            Verb::Lint {
                paths: Vec::new(),
                repo: None,
                deny_warnings: false,
                records: true,
                rename: Some(write),
            },
        )
    };
    let (dry_out, dry_exit) = rename(false)?;
    assert_eq!(dry_exit, 0, "{dry_out}");
    assert!(dry_out.contains(mv_a));
    assert!(w.kb.join("inventory/assets/wrong-name.json").exists());
    put(
        &w,
        "inventory/assets/right-name.json",
        "{\"id\": \"right-name\", \"name\": \"Existing\"}\n",
    )?;
    let (conflict_out, conflict_exit) = rename(true)?;
    assert_eq!(conflict_exit, 2, "{conflict_out}");
    assert!(
        conflict_out.contains("target already exists"),
        "{conflict_out}"
    );
    assert!(w.kb.join("inventory/assets/wrong-name.json").exists());
    fs::remove_file(w.kb.join("inventory/assets/right-name.json"))?;
    let (write_out, write_exit) = rename(true)?;
    assert_eq!(write_exit, 0, "{write_out}");
    assert!(!w.kb.join("inventory/assets/wrong-name.json").exists());
    assert!(w.kb.join("inventory/assets/right-name.json").exists());
    assert!(
        w.kb.join("inventory/relationships/depends-on__right-name__other.json")
            .exists()
    );
    Ok(())
}

#[test]
fn duplicate_path_ids_and_case_only_collisions_are_lint_errors() -> TestResult {
    let w = empty_kb()?;
    // Duplicate path ID: both flat `.md` and folder `/proposal.md` claim proposal/decision/2026-01-01-dup.
    let body = "---\nid: decision/2026-01-01-dup\nkind: decision\ntitle: Dup\nstatus: accepted\n---\n\n## Why\n\nTest.\n";
    put(&w, "proposals/decision/2026-01-01-dup.md", body)?;
    put(&w, "proposals/decision/2026-01-01-dup/proposal.md", body)?;
    // Case-only ID collision on assets: `Api` vs `api`.
    put(
        &w,
        "inventory/assets/Api.json",
        "{\"id\": \"Api\", \"name\": \"Api\"}\n",
    )?;
    put(
        &w,
        "inventory/assets/api.json",
        "{\"id\": \"api\", \"name\": \"api\"}\n",
    )?;
    let lint = writfold_kb::run(&w.request(Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: true,
        rename: None,
    }))?;
    assert_eq!(lint.exit, 2, "{}", lint.text);
    let diags: Vec<_> = lint
        .shown
        .iter()
        .flat_map(|r| r.diagnostics.iter())
        .collect();
    assert!(
        diags.iter().any(|d| d.code == "identity.duplicate"
            && d.message.contains("proposals/decision/2026-01-01-dup.md")),
        "{diags:#?}"
    );
    assert!(
        diags
            .iter()
            .any(|d| d.code == "identity.case_collision" && d.file == "inventory/assets/Api.json"),
        "{diags:#?}"
    );
    assert!(
        diags
            .iter()
            .any(|d| d.code == "identity.case_collision" && d.file == "inventory/assets/api.json"),
        "{diags:#?}"
    );
    Ok(())
}
