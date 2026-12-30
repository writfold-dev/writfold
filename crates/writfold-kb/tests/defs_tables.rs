//! The definition reader's tables, quoted keys and booleans (#290): the
//! faults of a table header, a table given twice, a key given twice in
//! one, a table where a value was written, and a quoted key that is not
//! closed, each with a golden rendering; and the flat schemas, which
//! keep refusing all of it with the diagnostics they always had.
//! `WRITFOLD_KB_BLESS=1` rewrites the goldens.
use std::path::Path;
use writfold_kb::defs::toml::{self, Dialect};
use writfold_kb::defs::{Sink, Slot, Value};
use writfold_sources::diag::{Style, render};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn golden(name: &str, actual: &str) -> TestResult {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var_os("WRITFOLD_KB_BLESS").is_some() {
        std::fs::write(&file, actual)?;
        return Ok(());
    }
    let expected = std::fs::read_to_string(&file).map_err(|e| format!("{name}: {e}"))?;
    if expected != actual {
        return Err(
            format!("golden {name} differs\n--- expected\n{expected}--- actual\n{actual}").into(),
        );
    }
    Ok(())
}

fn read(text: &str, dialect: Dialect) -> (toml::Doc, String) {
    let mut sink = Sink::new("kinds/service.toml", text);
    let doc = toml::read_in(text, &mut sink, dialect);
    (doc, render(&sink.report(), &Style::plain()))
}

/// One golden file, one section per case.
fn cases(name: &str, all: &[(&str, &str)]) -> TestResult {
    let mut out = String::new();
    for (title, text) in all {
        let (_, shown) = read(text, Dialect::Tables);
        assert!(!shown.is_empty(), "{title}: nothing was reported");
        out.push_str(&format!("=== {title}\n{shown}\n"));
    }
    golden(name, &out)
}

#[test]
fn a_bad_table_header_is_reported_where_it_goes_wrong() -> TestResult {
    cases(
        "defs-tables-header.txt",
        &[
            (
                "not closed",
                "is_a = \"workload\"\n[field.latency\ntype = \"integer\"\n",
            ),
            ("empty segment", "[field..latency]\ntype = \"integer\"\n"),
            ("no name", "[]\n"),
            ("trailing dot", "[field.]\n"),
            ("two words", "[field latency]\n"),
            ("array of tables", "[[field]]\ntype = \"integer\"\n"),
            ("text after it", "[field.latency] type = \"integer\"\n"),
        ],
    )
}

#[test]
fn a_table_given_twice_and_a_key_given_twice_in_one() -> TestResult {
    cases(
        "defs-tables-twice.txt",
        &[
            (
                "duplicate table",
                "[field.latency]\ntype = \"integer\"\n\n[field.latency]\ntype = \"string\"\n",
            ),
            (
                "duplicate key in a table",
                "[field.latency]\ntype = \"integer\"\nminimum = 0\ntype = \"string\"\n",
            ),
        ],
    )?;
    // The same key in two different tables is not a duplicate.
    let (doc, shown) = read(
        "[field.a]\ntype = \"integer\"\n[field.b]\ntype = \"string\"\n",
        Dialect::Tables,
    );
    assert!(shown.is_empty(), "{shown}");
    assert_eq!(doc.tables.len(), 2);
    Ok(())
}

#[test]
fn a_table_where_a_value_was_written() -> TestResult {
    cases(
        "defs-tables-value.txt",
        &[(
            "table named like a value",
            "is_a = \"workload\"\n\n[is_a]\ntype = \"string\"\n",
        )],
    )
}

#[test]
fn an_unterminated_quoted_key() -> TestResult {
    cases(
        "defs-tables-quoted.txt",
        &[
            ("double quote", "[needs]\n\"deprecated -> retired = 1\n"),
            (
                "single quote",
                "[needs]\n'deprecated -> retired = [\"x\"]\n",
            ),
            ("empty key", "[needs]\n\"\" = [\"x\"]\n"),
        ],
    )
}

#[test]
fn quoted_keys_booleans_and_nested_headers_read() -> TestResult {
    let text = "is_a = \"workload\"\n[field.latency]\ntype = \"integer\"\nminimum = 0\nhot = true\ncold = false\n[needs]\n\"deprecated -> retired\" = [\"gate:decommission\"]\n[ 'a b' . c ]\n";
    let (doc, shown) = read(text, Dialect::Tables);
    assert!(shown.is_empty(), "{shown}");
    let field = doc.table(&["field", "latency"]).ok_or("no field table")?;
    let value = |key: &str| match field.get(key).map(|e| &e.value) {
        Some(Slot::Value(v)) => Some(v.value.clone()),
        _ => None,
    };
    assert_eq!(value("minimum"), Some(Value::Int(0)));
    assert_eq!(value("hot"), Some(Value::Bool(true)));
    assert_eq!(value("cold"), Some(Value::Bool(false)));
    let needs = doc.table(&["needs"]).ok_or("no needs table")?;
    assert_eq!(needs.entries.len(), 1);
    assert_eq!(needs.entries[0].key.value, "deprecated -> retired");
    assert!(doc.table(&["a b", "c"]).is_some());
    // Every key and value keeps its span: the key's bytes are the quoted text.
    let key = &needs.entries[0].key;
    let (start, end) = (
        usize::try_from(key.span.start)?,
        usize::try_from(key.span.end)?,
    );
    assert_eq!(&text[start..end], "\"deprecated -> retired\"");
    Ok(())
}

#[test]
fn flat_schemas_refuse_tables_quoted_keys_and_booleans_as_before() {
    for (text, why) in [
        ("[gate]\nid = \"x\"\n", "tables are not used in these files"),
        ("\"a\" = 1\n", "quoted keys are not used in these files"),
        ("a = true\n", "booleans are not used in these files"),
    ] {
        let (_, shown) = read(text, Dialect::Flat);
        assert!(shown.contains(why), "{text:?}: {shown}");
        assert!(shown.contains("syntax.subset"), "{shown}");
    }
}

#[test]
fn a_refused_table_still_has_its_keys_read() {
    let text = "[field.a]\ntype = \"integer\"\ntype = \"string\"\n[[x]]\nq = \"open\n";
    let (_, shown) = read(text, Dialect::Tables);
    for code in ["key.twice", "syntax.subset", "syntax.unclosed-string"] {
        assert!(shown.contains(code), "{code}: {shown}");
    }
}

#[test]
fn rows_read_each_double_bracket_header_as_its_own_table_in_the_rows_dialect_only() {
    let text = "[[before]]\nid = \"a\"\n[[before]]\nid = \"b\"\n[[stop]]\nid = \"c\"\n";
    let (doc, shown) = read(text, Dialect::Rows);
    assert!(shown.is_empty(), "{shown:?}");
    assert_eq!(doc.rows("before").count(), 2);
    assert_eq!(doc.rows("stop").count(), 1);
    let (_, refused) = read(text, Dialect::Tables);
    assert!(
        !refused.is_empty(),
        "arrays of tables stay refused in Tables"
    );
}
