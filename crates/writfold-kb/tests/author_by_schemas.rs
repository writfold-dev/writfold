//! Boundary check #3 for law W (#1717): every record schema (and record
//! site) in `writfold-kb` that writes a `"by"` key maps to an `author::Act`,
//! and an unmapped schema with a `"by"` key fails the check.
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use writfold_core::author::{self, Act, Author, Policy, Takes, Witness};

/// Every record schema carrying a `"by"` key and the `author::Act` variant(s)
/// that file it (RFC `docs/rfcs/2026-12-26-who-said-it.md`).
fn schema_acts(schema: &str) -> Option<&'static [Act]> {
    match schema {
        "writfold-statement/1" => Some(&[Act::Attest, Act::Waive, Act::SetAside]),
        "writfold-cover/1" => Some(&[
            Act::CoverSupported,
            Act::CoverNoneFound,
            Act::CoverNotApplicable,
            Act::CoverUnsupported,
        ]),
        "writfold-delivery-post/1" => Some(&[Act::Posted]),
        "writfold-delivery-withdrawn/1" => Some(&[Act::Withdraw]),
        "writfold-invocation/1" => Some(&[Act::Prepared]),
        "writfold-plan-event/1" | "writfold-plan-event/2" => Some(&[Act::Skip]),
        "writfold-policy-pin/1" => Some(&[Act::Repin]),
        "writfold-plan-adoption/1" => Some(&[Act::Adopt]),
        "writfold-plan-revision/1" => Some(&[Act::Revise]),
        "writfold-report/1" => Some(&[Act::Report]),
        "writfold-run/1" | "writfold-run-state/1" => Some(&[Act::Reopen, Act::Close]),
        "markdown-decision" => Some(&[Act::Accept, Act::DecideOther]),
        "markdown-lifecycle" => Some(&[Act::LifecycleBack, Act::LifecycleOn]),
        "gate-attempts-ledger" => Some(&[Act::Void]),
        _ => None,
    }
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if !name.ends_with("_tests.rs") && name != "tests.rs" {
                out.push(path);
            }
        }
    }
}

/// Extract `"writfold-<name>/<digits>"` schema constants declared in `src`.
fn declared_schemas(src: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in src.lines() {
        let trimmed = line.trim();
        if !(trimmed.starts_with("pub const SCHEMA")
            || trimmed.starts_with("const SCHEMA")
            || trimmed.starts_with("pub const ROUTED"))
        {
            continue;
        }
        if let Some(start) = trimmed.find("\"writfold-") {
            let rest = &trimmed[start + 1..];
            if let Some(end) = rest.find('"') {
                found.push(rest[..end].to_owned());
            }
        }
    }
    found
}

/// Whether a record module serializes or parses a `"by"` field.
fn writes_by_key(src: &str) -> bool {
    src.contains("\"by\":")
        || src.contains("(\"by\",")
        || src.contains("\"by\" =")
        || src.contains("[\"by\"]")
        || src.contains(", \"by\")")
}

/// Return any schema names that have no `Act` mapping.
fn unmapped_schemas<'a>(schemas: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    schemas
        .into_iter()
        .filter(|s| schema_acts(s).is_none_or(<[Act]>::is_empty))
        .map(str::to_owned)
        .collect()
}

#[test]
fn every_record_schema_with_by_key_maps_to_an_act() {
    let src_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    collect_rs_files(&src_root, &mut files);
    files.sort();

    let mut discovered = BTreeSet::new();
    for file in &files {
        let Ok(text) = fs::read_to_string(file) else {
            continue;
        };
        if !writes_by_key(&text) {
            continue;
        }
        for schema in declared_schemas(&text) {
            discovered.insert(schema);
        }
    }
    assert!(
        discovered.len() >= 10,
        "expected to discover >=10 schemas with a \"by\" key, got {:?}",
        discovered
    );

    // Non-JSON / multi-schema record sites that also write `by`:
    for site in [
        "writfold-run/1",
        "markdown-decision",
        "markdown-lifecycle",
        "gate-attempts-ledger",
    ] {
        discovered.insert(site.to_owned());
    }

    let missing = unmapped_schemas(discovered.iter().map(String::as_str));
    assert!(
        missing.is_empty(),
        "record schemas with a \"by\" key missing from author::Act table: {:?}",
        missing
    );

    // Every mapped Act must be total under `author::class`, `author::has_key`, and `author::counts`.
    let defaults = Policy {
        meets: author::default_takes(author::Class::Meets),
        sets_aside: author::default_takes(author::Class::SetsAside),
        reopens: author::default_takes(author::Class::Reopens),
        decides: author::default_takes(author::Class::Decides),
        settles: author::default_takes(author::Class::Settles),
    };
    for schema in &discovered {
        let acts = schema_acts(schema).unwrap_or(&[]);
        assert!(!acts.is_empty(), "schema {schema} mapped to no Acts");
        for &act in acts {
            let _ = author::class(act);
            let _ = author::has_key(act);
            let _ = author::counts(&defaults, act, Witness::None);
        }
    }
}

#[test]
fn planted_unmapped_schema_with_by_key_is_caught() {
    let missing = unmapped_schemas(["writfold-statement/1", "writfold-unmapped-planted/1"]);
    assert_eq!(missing, vec!["writfold-unmapped-planted/1".to_owned()]);
}

#[test]
fn planted_witness_never_elevates_none_to_operator() {
    assert_ne!(author::author(Witness::None), Author::Operator);
    assert_ne!(author::author(Witness::Harness), Author::Operator);
    assert_ne!(author::author(Witness::Marker), Author::Operator);
    assert_eq!(author::author(Witness::Answer), Author::Operator);
    assert_eq!(author::author(Witness::Typed), Author::Operator);
    let open = Policy {
        meets: Takes {
            model: true,
            operator: true,
            unwitnessed: true,
        },
        sets_aside: Takes {
            model: true,
            operator: true,
            unwitnessed: true,
        },
        reopens: Takes {
            model: true,
            operator: true,
            unwitnessed: true,
        },
        decides: Takes {
            model: true,
            operator: true,
            unwitnessed: true,
        },
        settles: Takes {
            model: true,
            operator: true,
            unwitnessed: true,
        },
    };
    assert!(!author::counts(&open, Act::AllowPush, Witness::None));
    assert!(!author::counts(&open, Act::Publish, Witness::Harness));
    assert!(!author::counts(&open, Act::Settle, Witness::None));
}
