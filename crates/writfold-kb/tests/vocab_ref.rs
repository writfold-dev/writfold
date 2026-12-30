//! List fields and `type = "ref"` (#940): each item judged by
//! `vocab::each`, a `ref` read as a relationship's end is, presence for a
//! list key, and a write refused by the declaration.
mod support;

use support::vocab::{context, link, put, put_asset, put_kind, put_relation, row_of, verb};
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::write::Write;
use writfold_kb::write::asset::Asset;

const FIELDS: &str = "[field.tags]\ntype = \"list\"\nitems = \"string\"\nenum = [\"frontend\", \"backend\"]\n\
[field.ports]\ntype = \"list\"\nitems = \"integer\"\nminimum = 1\nnullable = true\n\
[field.label]\ntype = \"string\"\n\
[field.steward]\ntype = \"ref\"\nto = [\"team\"]\n\
[field.after]\ntype = \"ref\"\n\
[field.mates]\ntype = \"list\"\nitems = \"ref\"\nto = [\"team\"]\n";

fn declared() -> TestResult<World> {
    let w = world(&[])?;
    // The fixture's own records are of kinds this vocabulary does not say.
    for dir in ["inventory/assets", "inventory/relationships"] {
        for entry in std::fs::read_dir(w.kb.join(dir))? {
            std::fs::remove_file(entry?.path())?;
        }
    }
    for (name, extra) in [("team", ""), ("squad", "is_a = \"team\"\n"), ("host", "")] {
        put_kind(&w, name, extra)?;
    }
    put_kind(&w, "service", FIELDS)?;
    for (id, kind) in [("quay", "team"), ("tide", "squad"), ("box", "host")] {
        put_asset(&w, id, kind, "active")?;
    }
    put_asset(&w, "loose", "", "active")?;
    Ok(w)
}

/// Another name `name` on the asset `id`.
fn alias(w: &World, id: &str, kind: &str, name: &str) -> TestResult {
    let record = format!(
        "{{\"id\": \"{id}\", \"kind\": \"{kind}\", \"name\": \"{id}\", \"owner\": \"team-quay\", \
         \"lifecycle\": \"active\", \"aliases\": [\"{name}\"]}}\n"
    );
    put(w, &format!("inventory/assets/{id}.json"), &record)
}

/// The service `a` with `values`: its row's `vocab:` lines and whether the
/// row says it cannot be told.
fn said(w: &World, values: &str) -> TestResult<(Vec<String>, bool)> {
    let record = format!(
        "{{\"id\": \"a\", \"kind\": \"service\", \"name\": \"A\", \"lifecycle\": \"active\", {values}}}\n"
    );
    // The same record again is no change to commit.
    let held = std::fs::read_to_string(w.kb.join("inventory/assets/a.json")).unwrap_or_default();
    if held != record {
        put(w, "inventory/assets/a.json", &record)?;
    }
    let (text, _) = context(w, "a")?;
    let lines: Vec<&str> = row_of(&text, "a");
    let untyped = lines.first().is_some_and(|row| row.contains("untyped"));
    let lines = lines.into_iter().skip(1).map(str::to_owned).collect();
    Ok((lines, untyped))
}

fn one_line(w: &World, values: &str, holds: &str) -> TestResult {
    let (lines, _) = said(w, values)?;
    assert_eq!(lines.len(), 1, "{values}: {lines:?}");
    assert!(lines[0].contains(holds), "{values}: {lines:?}");
    Ok(())
}

#[test]
fn a_list_fits_item_by_item() -> TestResult {
    let w = declared()?;
    let good =
        "\"tags\": [\"frontend\", \"backend\"], \"ports\": [], \"mates\": [\"quay\", \"tide\"]";
    assert_eq!(said(&w, good)?.0, [""; 0]);
    assert_eq!(said(&w, "\"ports\": null")?.0, [""; 0]);
    one_line(&w, "\"tags\": [\"frontend\", 3]", ": item 2 is 3")?;
    one_line(&w, "\"tags\": [\"web\", 3]", ": item 1 is \"web\"")?;
    one_line(
        &w,
        "\"tags\": \"frontend\"",
        "and this asset has \"frontend\"",
    )?;
    one_line(&w, "\"tags\": null", "and this asset has null")?;
    one_line(&w, "\"ports\": [null]", ": item 1 is null")?;
    one_line(&w, "\"ports\": [80, 0]", ": item 2 is 0")?;
    one_line(
        &w,
        "\"label\": [\"x\"]",
        "takes a string, and this asset has [\"x\"]",
    )?;
    one_line(
        &w,
        "\"mates\": [\"quay\", \"box\"]",
        "takes a list, each item the name of an asset of kind team: item 2 is \"box\", and \"box\" is a host",
    )?;
    // A doubt is not a misfit, and one bad item decides past it.
    let (_, untyped) = said(&w, "\"mates\": [\"quay\", \"gone\"]")?;
    assert!(untyped);
    let (_, untyped) = said(&w, "\"mates\": [\"gone\", \"box\"]")?;
    assert!(!untyped);
    Ok(())
}

#[test]
fn a_ref_is_read_as_an_end_is() -> TestResult {
    let w = declared()?;
    assert_eq!(said(&w, "\"steward\": \"quay\"")?.0, [""; 0]);
    assert_eq!(said(&w, "\"after\": \"loose\"")?.0, [""; 0]);
    one_line(&w, "\"steward\": \"box\"", "and \"box\" is a host")?;
    one_line(&w, "\"steward\": 7", "and this asset has 7")?;
    let (lines, untyped) = said(&w, "\"steward\": \"team-nope\"")?;
    assert!(untyped, "{lines:?}");
    assert!(lines[0].contains("is not an asset in this KB"), "{lines:?}");
    let (text, code) = verb(
        &w,
        Verb::Vocab {
            check: true,
            rule: None,
        },
    )?;
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("vocabulary=unknown"), "{text}");
    for values in [
        "\"after\": \"nope\"",
        "\"after\": \"\"",
        "\"steward\": \"loose\"",
    ] {
        let (lines, untyped) = said(&w, values)?;
        assert!(untyped, "{values}: {lines:?}");
    }
    alias(&w, "quay", "team", "the-quay")?;
    assert_eq!(said(&w, "\"steward\": \"the-quay\"")?.0, [""; 0]);
    alias(&w, "tide", "squad", "the-quay")?;
    let (lines, untyped) = said(&w, "\"steward\": \"the-quay\"")?;
    assert!(untyped, "{lines:?}");
    assert!(
        lines[0].contains("is another name of two records"),
        "{lines:?}"
    );
    Ok(())
}

/// Every target, under every `to` list: the ref field and the
/// relationship's `to` give the same fit.
#[test]
fn a_ref_and_a_relationship_end_agree() -> TestResult {
    let w = declared()?;
    put_kind(&w, "lost", "is_a = \"nowhere\"\n")?;
    put_asset(&w, "adrift", "lost", "active")?;
    put_asset(&w, "odd", "undeclared", "active")?;
    alias(&w, "quay", "team", "the-quay")?;
    alias(&w, "box", "host", "both")?;
    alias(&w, "tide", "squad", "both")?;
    let targets = [
        "quay", "tide", "box", "loose", "adrift", "odd", "the-quay", "both", "missing",
    ];
    let lists = [
        "\"team\"",
        "\"squad\"",
        "\"host\"",
        "\"team\", \"host\"",
        "\"lost\"",
    ];
    let mut seen = std::collections::BTreeSet::new();
    for list in lists {
        put_kind(
            &w,
            "service",
            &format!("[field.steward]\ntype = \"ref\"\nto = [{list}]\n"),
        )?;
        put_relation(&w, "serves", &format!("to = [{list}]\n"))?;
        for target in targets {
            let (field, _) = said(&w, &format!("\"steward\": \"{target}\""))?;
            link(&w, "serves", "a", target)?;
            let (all, _) = verb(
                &w,
                Verb::Vocab {
                    check: true,
                    rule: None,
                },
            )?;
            let flag = |starts: &str| {
                let row = all.lines().find(|l| l.starts_with(starts));
                row.and_then(|l| l.split(' ').find(|word| word.starts_with("!vocab=")))
                    .map(str::to_owned)
            };
            assert_eq!(
                flag("asset a "),
                flag("relationship "),
                "{list} {target}: {field:?}\n{all}"
            );
            seen.insert(flag("relationship "));
            let name = format!("serves__a__{target}");
            std::fs::remove_file(w.kb.join(format!("inventory/relationships/{name}.json")))?;
        }
    }
    // Each of the three answers was met.
    assert_eq!(seen.len(), 3, "{seen:?}");
    Ok(())
}

#[test]
fn a_required_list_takes_items_of_any_type() -> TestResult {
    let w = declared()?;
    put_kind(
        &w,
        "service",
        "required = [\"ports\"]\n[field.ports]\ntype = \"list\"\nitems = \"integer\"\n",
    )?;
    assert_eq!(said(&w, "\"ports\": [80]")?.0, [""; 0]);
    one_line(&w, "\"ports\": []", "requires ports")?;
    // `has:` reads the key as `required` does.
    let held = |w: &World| -> TestResult<bool> {
        let request = w.request(Verb::FindWhere {
            expr: "is:service has:ports".into(),
            want: None,
        });
        Ok(writfold_kb::run(&request)?.text.contains("asset a "))
    };
    said(&w, "\"ports\": [80]")?;
    assert!(held(&w)?);
    said(&w, "\"ports\": []")?;
    assert!(!held(&w)?);
    Ok(())
}

#[test]
fn a_write_naming_nothing_is_refused() -> TestResult {
    let w = declared()?;
    let asset = |value: &str| {
        let fields = [format!("steward:string={value}")];
        let fields = fields.iter().filter_map(|f| f.parse().ok()).collect();
        Verb::Write(Write::Asset(Asset {
            id: "new-one".into(),
            kind: "service".into(),
            name: "B".into(),
            fields,
            ..Asset::default()
        }))
    };
    let Err(error) = writfold_kb::run(&w.request(asset("team-nope"))) else {
        return Err("written".into());
    };
    assert_eq!(error.exit_code(), 3);
    assert!(error.to_string().contains("is not an asset"), "{error}");
    assert!(!w.kb.join("inventory/assets/new-one.json").exists());
    verb(&w, asset("quay"))?;
    assert!(w.kb.join("inventory/assets/new-one.json").exists());
    Ok(())
}
