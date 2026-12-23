//! A field that allows `null` and a text of a known form (#939): a place
//! judged by `vocab::valued`, the reader's and the passes' faults, and a
//! write refused by the declaration.
mod support;

use support::vocab::{context, put, put_kind, row_of, verb};
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::write::Write;
use writfold_kb::write::asset::Asset;

const FIELDS: &str = "[field.expires]\ntype = \"string\"\nformat = \"date\"\nnullable = true\n\
[field.checked_on]\ntype = \"string\"\nformat = \"date\"\n\
[field.seen]\ntype = \"string\"\nformat = \"datetime\"\n\
[field.window]\ntype = \"string\"\nformat = \"duration\"\n\
[field.size]\ntype = \"integer\"\nnullable = true\nenum = [1, 2]\n\
[field.tier]\ntype = \"string\"\nformat = \"duration\"\nenum = [\"1d\", \"7d\"]\n";

/// A service `a` with `values` beside its kind, and the `vocab:` lines
/// `context` prints for it.
fn said(w: &World, values: &str) -> TestResult<Vec<String>> {
    let record = format!(
        "{{\"id\": \"a\", \"kind\": \"service\", \"name\": \"A\", \"lifecycle\": \"active\", {values}}}\n"
    );
    put(w, "inventory/assets/a.json", &record)?;
    let (text, _) = context(w, "a")?;
    let lines = row_of(&text, "a").into_iter().skip(1);
    Ok(lines.map(str::to_owned).collect())
}

fn declared() -> TestResult<World> {
    let w = world(&[])?;
    put_kind(&w, "service", FIELDS)?;
    Ok(w)
}

#[test]
fn null_fits_where_the_field_allows_it() -> TestResult {
    let w = declared()?;
    assert_eq!(said(&w, "\"expires\": null, \"size\": null")?, [""; 0]);
    let lines = said(&w, "\"checked_on\": null")?;
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains(
            "field \"checked_on\" of kind service takes a date (YYYY-MM-DD), and this asset has null"
        ),
        "{lines:?}"
    );
    // A nullable field is judged as before on every other value.
    let lines = said(&w, "\"expires\": 7, \"size\": 3")?;
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(
        lines[0].contains("a date (YYYY-MM-DD) or null"),
        "{lines:?}"
    );
    Ok(())
}

#[test]
fn a_text_has_its_form_or_is_a_misfit() -> TestResult {
    let w = declared()?;
    let good = "\"expires\": \"2026-12-23\", \"seen\": \"2026-12-23T14:02:00Z\", \
                \"window\": \"90d\", \"tier\": \"7d\"";
    assert_eq!(said(&w, good)?, [""; 0]);
    for (key, value) in [
        ("checked_on", "2026-13-45"),
        ("checked_on", "2026-1-001"),
        ("checked_on", "2026-12-23T14:02:00Z"),
        ("checked_on", " 2026-12-23"),
        ("seen", "2026-12-23"),
        ("seen", "2026-12-23T14:02Z"),
        ("seen", "2026-12-23T24:00:00Z"),
        ("window", "ninety days"),
        ("window", "none"),
        ("window", " 1d"),
        ("window", ""),
        // Of the form and no `enum` word, and the other way about.
        ("tier", "2d"),
    ] {
        let lines = said(&w, &format!("\"{key}\": \"{value}\""))?;
        assert_eq!(lines.len(), 1, "{key}={value:?}: {lines:?}");
    }
    let lines = said(&w, "\"window\": \"ninety days\"")?;
    assert!(
        lines[0].contains("takes a duration (<N>d or <N>h), and this asset has \"ninety days\""),
        "{lines:?}"
    );
    assert!(lines[0].contains("kinds/service.toml:"), "{lines:?}");
    Ok(())
}

#[test]
fn a_write_of_a_bad_form_is_refused_by_the_declaration() -> TestResult {
    let w = declared()?;
    let asset = |value: &str| {
        let fields = [format!("checked_on:string={value}")];
        let fields = fields.iter().filter_map(|f| f.parse().ok()).collect();
        Verb::Write(Write::Asset(Asset {
            id: "new-one".into(),
            kind: "service".into(),
            name: "B".into(),
            fields,
            ..Asset::default()
        }))
    };
    let Err(error) = writfold_kb::run(&w.request(asset("2026-13-45"))) else {
        return Err("written".into());
    };
    assert_eq!(error.exit_code(), 3);
    assert!(error.to_string().contains("takes a date"), "{error}");
    assert!(!w.kb.join("inventory/assets/new-one.json").exists());
    verb(&w, asset("2026-12-23"))?;
    assert!(w.kb.join("inventory/assets/new-one.json").exists());
    Ok(())
}
